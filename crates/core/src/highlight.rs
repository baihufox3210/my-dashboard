//! A small highlighter for code blocks. It marks comments, strings, numbers and keywords, which
//! is all the page's two-colour palette can show.

use crate::text::escape_into;

struct Rules {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    keywords: &'static str,
    /// SQL and HTML do not care about the case of keywords.
    any_case: bool,
}

const C_LIKE: &str = "abstract as async await auto bool break case catch char class concept const consteval constexpr continue crate default defer delete do double dyn elif else enum explicit export extends extern false final finally float fn for friend from func function go goto if impl implements import in inline instanceof int interface internal is let long loop macro match mod module mut namespace new nil null nullptr of operator override package private protected pub public range readonly ref return select self Self short signed sizeof static struct super switch template this throw throws trait true try type typedef typename typeof undefined union unsafe unsigned use using var virtual void volatile where while with yield";
const PYTHON: &str = "False None True and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return self try while with yield";
const SHELL: &str = "case do done elif else esac exit export fi for function if in local return select set source sudo then until while";
const SQL: &str = "add all alter and as asc begin between by cascade case check column commit constraint create cross default delete desc distinct drop else end exists explain foreign from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary references returning right rollback select set table then transaction trigger union unique update using values view when where with";

fn rules(language: &str) -> Option<Rules> {
    let c = |keywords| Rules { line: &["//"], block: Some(("/*", "*/")), quotes: "\"'`", keywords, any_case: false };
    Some(match language.to_ascii_lowercase().as_str() {
        "rust" | "rs" => Rules { quotes: "\"", ..c(C_LIKE) },
        "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "c" | "h" | "cpp" | "c++" | "cc" | "cs" | "csharp" | "java"
        | "kotlin" | "kt" | "go" | "swift" | "php" | "dart" | "arduino" | "ino" | "zig" => c(C_LIKE),
        "py" | "python" => Rules { line: &["#"], block: None, quotes: "\"'", keywords: PYTHON, any_case: false },
        "sh" | "bash" | "shell" | "zsh" | "console" | "fish" | "dockerfile" | "makefile" => {
            Rules { line: &["#"], block: None, quotes: "\"'", keywords: SHELL, any_case: false }
        }
        "toml" | "yaml" | "yml" | "ini" | "conf" | "nginx" | "env" => {
            Rules { line: &["#", ";"], block: None, quotes: "\"'", keywords: "true false null yes no on off", any_case: false }
        }
        "json" | "jsonc" | "json5" => Rules { line: &["//"], block: None, quotes: "\"", keywords: "true false null", any_case: false },
        "sql" | "sqlite" | "postgres" | "mysql" => {
            Rules { line: &["--"], block: Some(("/*", "*/")), quotes: "'\"", keywords: SQL, any_case: true }
        }
        "css" | "scss" | "less" => {
            Rules { line: &[], block: Some(("/*", "*/")), quotes: "\"'", keywords: "important media supports layer", any_case: false }
        }
        "html" | "xml" | "svg" | "vue" => Rules { line: &[], block: Some(("<!--", "-->")), quotes: "\"'", keywords: "", any_case: true },
        "lua" | "haskell" | "hs" => Rules {
            line: &["--"],
            block: None,
            quotes: "\"'",
            keywords: "and break do else elseif end false for function if in local nil not or repeat return then true until while",
            any_case: false,
        },
        _ => return None,
    })
}

fn span(out: &mut String, class: char, text: &str) {
    out.push_str("<i class=\"");
    out.push(class);
    out.push_str("\">");
    escape_into(out, text);
    out.push_str("</i>");
}

/// Escaped HTML of a code block, marked up when the language is known.
pub fn highlight(code: &str, language: &str) -> String {
    let mut out = String::with_capacity(code.len() * 3 / 2);
    let Some(rules) = rules(language) else {
        escape_into(&mut out, code);
        return out;
    };
    let mut rest = code;
    let mut previous = '\n';
    while let Some(c) = rest.chars().next() {
        let comment = rules.line.iter().find(|mark| rest.starts_with(**mark));
        // `#` and `;` only start a comment at the start of a word: `a#b` and `$#` do not.
        let length = if comment.is_some_and(|mark| mark.len() > 1 || previous.is_whitespace()) {
            let length = rest.find('\n').unwrap_or(rest.len());
            span(&mut out, 'c', &rest[..length]);
            length
        } else if let Some((open, close)) = rules.block.filter(|(open, _)| rest.starts_with(open)) {
            let length = rest[open.len()..].find(close).map_or(rest.len(), |at| open.len() + at + close.len());
            span(&mut out, 'c', &rest[..length]);
            length
        } else if rules.quotes.contains(c) {
            let length = string_length(rest, c);
            span(&mut out, 's', &rest[..length]);
            length
        } else if c.is_alphanumeric() || c == '_' {
            let length = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            let word = &rest[..length];
            let known = |keyword: &str| if rules.any_case { keyword.eq_ignore_ascii_case(word) } else { keyword == word };
            if c.is_ascii_digit() {
                span(&mut out, 'n', word);
            } else if rules.keywords.split(' ').any(known) {
                span(&mut out, 'k', word);
            } else {
                escape_into(&mut out, word);
            }
            length
        } else {
            escape_into(&mut out, &rest[..c.len_utf8()]);
            c.len_utf8()
        };
        previous = rest[..length].chars().next_back().unwrap_or(' ');
        rest = &rest[length..];
    }
    out
}

/// Length of a quoted string, closing quote included. Only template strings may span lines.
fn string_length(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' if quote != '`' => return index,
            _ if c == quote => return index + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_tokens() {
        assert_eq!(highlight("let x = 1; // hi", "rust"), "<i class=\"k\">let</i> x = <i class=\"n\">1</i>; <i class=\"c\">// hi</i>");
        assert_eq!(highlight("SELECT 'a'", "sql"), "<i class=\"k\">SELECT</i> <i class=\"s\">&#39;a&#39;</i>");
        assert_eq!(highlight("echo $# # done", "bash"), "echo $# <i class=\"c\"># done</i>");
    }

    #[test]
    fn unknown_languages_are_only_escaped() {
        assert_eq!(highlight("<b> & 1", ""), "&lt;b&gt; &amp; 1");
    }

    #[test]
    fn unfinished_input_ends() {
        for code in ["\"abc", "/* abc", "'a\\", "`中文\n", "é", ""] {
            for language in ["rust", "js", "python", "sql", "html"] {
                highlight(code, language);
            }
        }
    }
}
