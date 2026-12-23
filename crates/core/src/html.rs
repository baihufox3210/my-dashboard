//! HTML that somebody wrote by hand between their Markdown. It is their own page, so nearly
//! everything goes through. It cannot bring programs along, and `markdown::Writer` keeps it from
//! breaking out of its place on the page.

use crate::markdown::safe_url;

/// Elements without an end.
const EMPTY: [&str; 8] = ["area", "br", "col", "hr", "img", "source", "track", "wbr"];
/// Left out together with everything in them.
const PROGRAMS: [&str; 9] = ["applet", "embed", "frame", "frameset", "iframe", "noscript", "object", "script", "template"];
/// Elements that only the page around it may have. The words in them stay. Fields would become
/// part of the form in the admin.
const NOT_HERE: [&str; 17] = [
    "base", "body", "button", "datalist", "fieldset", "form", "head", "html", "input", "keygen", "link", "main", "meta", "option",
    "portal", "select", "textarea",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text between two tags, ready for the page.
    Text(String),
    Open {
        name: String,
        html: String,
        /// Whether it has no end, or was closed at once.
        whole: bool,
    },
    Close(String),
}

struct Tag<'a> {
    name: String,
    closes: bool,
    /// Ends in `/>`.
    whole: bool,
    attributes: Vec<(&'a str, Option<&'a str>)>,
    length: usize,
}

/// Reads the tag at the start of a text.
fn tag(text: &str) -> Option<Tag<'_>> {
    let closes = text.starts_with("</");
    let named = &text[1 + usize::from(closes)..];
    let end = named.find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | ':')).unwrap_or(named.len());
    let (name, mut rest) = named.split_at(end);
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut tag = Tag { name: name.to_owned(), closes, whole: false, attributes: Vec::new(), length: 0 };
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('>') {
            tag.length = text.len() - after.len();
            return Some(tag);
        }
        tag.whole = rest.starts_with("/>");
        if let Some(after) = rest.strip_prefix(['/', '=']) {
            rest = after;
            continue;
        }
        let (name, after) = rest.split_at(rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))?);
        rest = after;
        let Some(value) = after.trim_start().strip_prefix('=').map(str::trim_start) else {
            tag.attributes.push((name, None));
            continue;
        };
        let (value, after) = match value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            Some(quote) => value[1..].split_once(quote)?,
            None => value.split_at(value.find(|c: char| c.is_whitespace() || c == '>')?),
        };
        tag.attributes.push((name, Some(value)));
        rest = after;
    }
}

/// Addresses stay as they were written, so one that hides its beginning is not trusted.
fn fine(name: &str, value: &str) -> bool {
    match name {
        "href" | "xlink:href" | "src" | "poster" | "cite" => {
            let start = value.trim_start().split(['/', '?', '#']).next().unwrap_or_default();
            (!start.contains('&') && safe_url(start)) || (name == "src" && value.starts_with("data:image/"))
        }
        "action" | "formaction" | "srcdoc" | "ping" | "autofocus" | "contenteditable" => false,
        _ => !name.starts_with("on"),
    }
}

fn open(tag: &Tag) -> Piece {
    let lower = tag.name.to_ascii_lowercase();
    let empty = EMPTY.contains(&lower.as_str());
    let mut html = format!("<{}", tag.name);
    for (name, value) in &tag.attributes {
        let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '_' | '.'));
        if !plain || !fine(&name.to_ascii_lowercase(), value.unwrap_or_default()) {
            continue;
        }
        html.push(' ');
        html.push_str(name);
        if let Some(value) = value {
            html.push_str(&format!("=\"{}\"", value.replace('"', "&quot;").replace('<', "&lt;")));
        }
    }
    html.push('>');
    if tag.whole && !empty {
        html.push_str(&format!("</{}>", tag.name));
    }
    Piece::Open { name: lower, html, whole: tag.whole || empty }
}

/// Where an element ends that starts with this tag: before its last tag, and after it.
fn end(text: &str, name: &str) -> (usize, usize) {
    let lower = text.to_ascii_lowercase();
    let from = lower.find(&format!("</{name}")).unwrap_or(text.len());
    (from, text[from..].find('>').map_or(text.len(), |length| from + length + 1))
}

/// Takes HTML apart. Comments are left out, and so is what does not belong on a page.
pub fn pieces(source: &str) -> Vec<Piece> {
    fn say(pieces: &mut Vec<Piece>, words: &str) {
        match pieces.last_mut() {
            Some(Piece::Text(last)) => last.push_str(words),
            _ if words.is_empty() => {}
            _ => pieces.push(Piece::Text(words.to_owned())),
        }
    }
    let mut pieces = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find('<') {
        say(&mut pieces, &rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
            continue;
        }
        let Some(tag) = tag(rest) else {
            say(&mut pieces, "&lt;");
            rest = &rest[1..];
            continue;
        };
        rest = &rest[tag.length..];
        let name = tag.name.to_ascii_lowercase();
        if tag.closes {
            pieces.push(Piece::Close(name));
        } else if PROGRAMS.contains(&name.as_str()) {
            rest = &rest[end(rest, &name).1..];
        } else if name == "style" {
            // Counts for this page only, whatever it is called.
            let (inside, after) = end(rest, &name);
            let rules = rest[..inside].replace('<', "\\3c ");
            pieces.push(Piece::Open { name, html: format!("<style>@scope (.story){{{rules}\n}}</style>"), whole: true });
            rest = &rest[after..];
        } else if !NOT_HERE.contains(&name.as_str()) {
            pieces.push(open(&tag));
        }
    }
    say(&mut pieces, rest);
    pieces
}

/// The words of every heading in a page.
pub fn headings(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = page;
    while let Some(at) = rest.find("<h") {
        rest = &rest[at..];
        let Some(tag) = tag(rest).filter(|tag| matches!(tag.name.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")) else {
            rest = &rest[2..];
            continue;
        };
        rest = &rest[tag.length..];
        let inside = &rest[..end(rest, &tag.name).0];
        let words = pieces(inside).into_iter().filter_map(|piece| if let Piece::Text(words) = piece { Some(words) } else { None });
        found.push(words.collect());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(source: &str) -> String {
        pieces(source)
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text) => text,
                Piece::Open { html, .. } => html,
                Piece::Close(name) => format!("</{name}>"),
            })
            .collect()
    }

    #[test]
    fn most_of_it_stays() {
        for same in [
            "<div align=\"center\"><b>粗</b> 字 &amp; 字</div>",
            "<details open><summary>更多</summary>內容</details>",
            "<svg viewBox=\"0 0 4 4\"><path d=\"M0 0h4\"></path></svg>",
            "<a href=\"https://example.com/?a=1&amp;b=2#c\" style=\"color:red\" data-x=\"1\">連結</a>",
            "<img src=\"/uploads/a.webp\" alt=\"\">",
        ] {
            assert_eq!(html(same), same);
        }
        assert_eq!(html("<P Align = center class='a \"b\"' hidden>x</P>"), "<P Align=\"center\" class=\"a &quot;b&quot;\" hidden>x</p>");
        assert_eq!(html("<path d='M0 0' /><br/>"), "<path d=\"M0 0\"></path><br>");
        assert_eq!(html("1 < 2 <3 <"), "1 &lt; 2 &lt;3 &lt;");
    }

    #[test]
    fn programs_and_fields_stay_out() {
        assert_eq!(html("a<script>alert('<b>')</script>b<!-- 不會\n出現 -->c<!doctype html>d"), "abcd");
        assert_eq!(html("a<iframe src=x>"), "a");
        assert_eq!(html("<form action=x><input name=name>字</form>"), "字</form>", "`Writer` knows that this one was never opened");
        assert_eq!(html("<a href=javascript:alert(1) onclick=\"x()\" title=t>a</a>"), "<a title=\"t\">a</a>");
        assert_eq!(html("<a href=\"java&#115;cript:alert(1)\">a</a>"), "<a>a</a>");
        assert_eq!(
            html("<img src=\"data:image/png;base64,AA==\"><img src=\"data:text/html,x\">"),
            "<img src=\"data:image/png;base64,AA==\"><img>"
        );
        assert_eq!(html("<style>.rows{color:red}</style>"), "<style>@scope (.story){.rows{color:red}\n}</style>");
    }

    #[test]
    fn odd_input_ends() {
        for source in [
            "<",
            "</",
            "<a",
            "<a b",
            "<a b=",
            "<a b=\"",
            "<a b='x'",
            "<a / = >",
            "<!--",
            "<!",
            "<style>",
            "<script",
            "<中>",
            "<a\u{3000}b>",
        ] {
            pieces(source);
            headings(source);
        }
    }

    #[test]
    fn finds_headings() {
        assert_eq!(headings("<h2 id=\"a\">一 <a href=\"/\">二</a></h2><hr><h3>三</h3><header>四</header><h4>"), ["一 二", "三", ""]);
    }
}
