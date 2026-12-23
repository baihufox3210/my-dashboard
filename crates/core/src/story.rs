//! What somebody says about themselves, written as code: Markdown and HTML, as in the README of a
//! profile on GitHub. How the lines are written decides how they are set, and no words are added.
//!
//! | Code | On the page |
//! |---|---|
//! | the first `# ` | the large sentence |
//! | a line of `#Rust #Linux` | topics |
//! | a fence called `console` | a card with a terminal, in which lines with `$` are typed |
//! | lines of `\| 平台 \| Linux \|` without a heading | a card with rows of a name and what belongs to it |
//! | `### [Name](https://…)`, a text, and a line of `` `Rust` `SQLite` `` | a card for a project |
//! | a fence called `github` around the name of an account | cards with what that account did in the past year |
//! | any other text, up to one of these or a `---` | a card |
//! | `## ` | a heading above the cards that follow |

use crate::html;
use crate::markdown::{self, Block, Node, Writer, ease_emphasis, parse_with_starts, plain_into};
use crate::text::{escape, is_cjk, squeeze, verses};
use pulldown_cmark::{CodeBlockKind, HeadingLevel, Tag};

/// A sentence with more characters than this is set smaller.
const LONG: usize = 48;
/// Names in rows that are wider than so many Chinese characters go above what belongs to them
/// where there is little room.
const WIDE: f64 = 6.0;
/// What stands before a command.
const PROMPTS: [&str; 5] = ["$", "%", "#", ">", "❯"];
/// Seconds: for a key, before somebody types, until a command answers, and between its lines.
const KEY: f64 = 0.045;
const THOUGHT: f64 = 0.35;
const WORK: f64 = 0.25;
const LINE: f64 = 0.07;

pub struct Options<'a> {
    pub page: markdown::Options<'a>,
    /// What there is to show about an account on GitHub.
    pub github: &'a dyn Fn(&str) -> Option<String>,
}

#[derive(Debug, Default)]
pub struct Story {
    pub statement: String,
    /// The page in pieces: what stands alone, and the cards.
    pub blocks: Vec<Block>,
    /// Accounts on GitHub that it wants to know about.
    pub accounts: Vec<String>,
}

impl Story {
    pub fn read(source: &str, options: &Options) -> Self {
        let (whole, lines) = complete(source);
        let eased = ease_emphasis(&whole);
        let (nodes, starts) = parse_with_starts(&eased, true);
        let (mut counted, mut line) = (0, 0);
        let lines = starts.into_iter().map(|start| {
            line += eased[counted..start].matches('\n').count();
            counted = start;
            lines[line]
        });
        let count =
            |wanted| nodes.iter().filter(|node| matches!(node, Node::Element(Tag::Heading { level, .. }, _) if *level == wanted)).count();
        let headed = count(HeadingLevel::H1) > 1 || count(HeadingLevel::H2) > 0;
        let writer = Writer::below(&options.page, if headed { 2 } else { 3 });
        let mut press = Press { writer, options, story: Self::default(), begun: 0 };
        press.print(&nodes, &lines.collect::<Vec<_>>());
        press.story
    }

    pub fn html(&self) -> String {
        self.blocks.iter().map(|block| block.html.as_str()).collect()
    }

    /// Everything that is set in the font of the titles.
    pub fn titles(&self) -> Vec<String> {
        self.blocks.iter().flat_map(|block| html::headings(&block.html)).chain([self.statement.clone()]).collect()
    }
}

struct Press<'a> {
    writer: Writer<'a>,
    options: &'a Options<'a>,
    story: Story,
    /// The line on which the present piece begins.
    begun: usize,
}

impl Press<'_> {
    fn print(&mut self, nodes: &[Node], lines: &[usize]) {
        let mut at = 0;
        while let Some(node) = nodes.get(at) {
            self.cut(lines[at]);
            let rest = &nodes[at..];
            at += match node {
                Node::Rule => 1,
                Node::Element(Tag::Heading { level: HeadingLevel::H1, .. }, title) if self.story.statement.is_empty() => {
                    let mut text = String::new();
                    plain_into(&mut text, title);
                    self.writer.push(&statement(&text));
                    self.story.statement = lines_of(&text).concat();
                    1
                }
                Node::Element(Tag::Heading { level: HeadingLevel::H1 | HeadingLevel::H2, .. }, title) => {
                    self.writer.heading(2, title);
                    1
                }
                Node::Element(Tag::Paragraph, children) if topics_of(children).is_some() => {
                    self.block(node);
                    1
                }
                _ if project(rest).is_some() => self.projects(rest),
                _ if is_fence(node, "github") => {
                    self.block(node);
                    1
                }
                _ if stands_alone(rest) => {
                    self.card("card", |press| press.block(node));
                    1
                }
                _ => self.text(rest),
            };
        }
        self.cut(lines.last().copied().unwrap_or_default());
        self.card("card prose", |press| press.writer.footnotes(nodes));
        self.cut(0);
    }

    /// Ends a piece, and says where the next one begins.
    fn cut(&mut self, line: usize) {
        let html = std::mem::take(&mut self.writer.page.html);
        let line = std::mem::replace(&mut self.begun, line);
        if !html.trim().is_empty() {
            self.story.blocks.push(Block { line, html });
        }
    }

    /// A frame around what is written, unless that is nothing that can be seen.
    fn card(&mut self, class: &str, write: impl FnOnce(&mut Self)) {
        let before = self.writer.page.html.len();
        self.writer.push(&format!("<div class=\"{class}\">"));
        let start = self.writer.page.html.len();
        write(self);
        self.writer.close(0);
        if self.writer.page.html[start..].trim().is_empty() {
            self.writer.page.html.truncate(before);
        } else {
            self.writer.push("</div>");
        }
    }

    /// Goes on until something else begins, but never leaves hand-written HTML in the middle.
    fn text(&mut self, nodes: &[Node]) -> usize {
        let mut length = 0;
        self.card("card prose", |press| {
            while length < nodes.len() && (length == 0 || press.writer.inside() || !stands_alone(&nodes[length..])) {
                press.block(&nodes[length]);
                length += 1;
            }
        });
        length
    }

    fn block(&mut self, node: &Node) {
        match node {
            Node::Element(Tag::Paragraph, children) => {
                if let Some(words) = topics_of(children) {
                    self.writer.push(&topics(&words));
                } else if let Some(names) = names(children).filter(|names| names.len() > 1) {
                    self.names(&names);
                } else {
                    self.writer.node(node);
                }
            }
            Node::Element(_, children) if is_fence(node, "console") || is_fence(node, "github") => {
                let code: String =
                    children.iter().filter_map(|node| if let Node::Text(text) = node { Some(text.as_str()) } else { None }).collect();
                if is_fence(node, "console") { self.terminal(code.trim_end()) } else { self.github(&code) }
            }
            Node::Element(Tag::Table(_), rows) if is_rows(rows) => self.rows(&rows[1..]),
            _ => self.writer.node(node),
        }
    }

    fn names(&mut self, names: &[&str]) {
        self.writer.push("<ul class=\"kit\">");
        for name in names {
            self.writer.push(&format!("<li>{}</li>", escape(name)));
        }
        self.writer.push("</ul>");
    }

    fn rows(&mut self, rows: &[Node]) {
        let rows: Vec<Vec<&[Node]>> = rows.iter().map(|row| inside(row).iter().map(inside).collect()).collect();
        let wide = rows.iter().filter_map(|row| row.first()).any(|name| width(name) > WIDE);
        self.writer.push(if wide { "<dl class=\"rows wide\">" } else { "<dl class=\"rows\">" });
        for row in &rows {
            self.writer.push("<div><dt>");
            self.writer.blocks(row.first().unwrap_or(&&[][..]));
            self.writer.push("</dt><dd>");
            for cell in row.iter().skip(1) {
                match names(cell) {
                    Some(names) => self.names(&names),
                    None => self.writer.blocks(cell),
                }
            }
            self.writer.push("</dd></div>");
        }
        self.writer.push("</dl>");
    }

    fn projects(&mut self, nodes: &[Node]) -> usize {
        let mut at = 0;
        self.writer.push("<div class=\"projects\">");
        while let Some(length) = project(&nodes[at..]) {
            self.project(&nodes[at..at + length]);
            at += length;
        }
        self.writer.push("</div>");
        at
    }

    fn project(&mut self, nodes: &[Node]) {
        self.writer.push("<article class=\"card\">");
        self.writer.heading(3, inside(&nodes[0]));
        for node in &nodes[1..] {
            match node {
                Node::Element(Tag::Paragraph, children) if names(children).is_some() => self.names(&names(children).unwrap_or_default()),
                _ => self.block(node),
            }
        }
        self.writer.close(0);
        self.writer.push("</article>");
    }

    /// When each line comes is written next to it, for those who see it being typed.
    fn terminal(&mut self, code: &str) {
        self.writer.push("<pre class=\"shell\">");
        let mut time = 0.0;
        let last = code.lines().count().saturating_sub(1);
        for (at, line) in code.lines().enumerate() {
            let (sign, command) = line.split_once(' ').unwrap_or((line, ""));
            if !PROMPTS.contains(&sign) {
                self.writer.push(&format!("<span style=\"--at:{time:.2}s\">{}\n</span>", escape(line)));
                time += LINE;
                continue;
            }
            time += THOUGHT;
            let keys = command.trim_end().chars().count();
            let sign = format!("<i>{}</i> ", escape(sign));
            if keys == 0 && at == last {
                self.writer.push(&format!(
                    "<button class=\"terminal\" type=\"button\" style=\"--at:{time:.2}s\" aria-label=\"開啟終端機\">{sign}<b></b></button>"
                ));
            } else {
                self.writer
                    .push(&format!("<span style=\"--at:{time:.2}s;--keys:{keys}\">{sign}<b>{}</b>\n</span>", escape(command.trim_end())));
                time += KEY * keys as f64 + WORK;
            }
        }
        self.writer.push("</pre>");
    }

    fn github(&mut self, code: &str) {
        let fine =
            |login: &&str| !login.is_empty() && login.len() <= 39 && login.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        for login in code.split_whitespace().map(|login| login.trim_start_matches('@')).filter(fine) {
            if let Some(html) = (self.options.github)(login) {
                self.writer.push(&html);
            }
            self.story.accounts.push(login.to_owned());
        }
    }
}

/// A sentence in large letters, in lines that end where it pauses.
pub fn statement(text: &str) -> String {
    let lines = lines_of(text);
    if lines.is_empty() {
        return String::new();
    }
    let long = lines.iter().map(|line| line.chars().count()).sum::<usize>() > LONG;
    let mut html = String::from(if long { "<p class=\"statement\" data-long>" } else { "<p class=\"statement\">" });
    for line in &lines {
        for verse in if long { vec![line.as_str()] } else { verses(line) } {
            html.push_str(&format!("<span>{}</span>", escape(verse)));
        }
    }
    html.push_str("</p>");
    html
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(squeeze).filter(|line| !line.is_empty()).collect()
}

/// What somebody cares about, as it is written on other sites.
pub fn topics(words: &[String]) -> String {
    if words.is_empty() {
        return String::new();
    }
    let words: String = words.iter().map(|word| format!("<span>#{}</span>", escape(word))).collect();
    format!("<p class=\"words\">{words}</p>")
}

/// What somebody who writes about an account sees until there is something to show.
pub fn unknown(login: &str) -> String {
    let login = escape(login);
    format!("<p class=\"card meta\">{login} 的數據還沒讀到。存檔時會去讀 github.com/{login}/{login} 裡 charts 資料夾的圖。</p>")
}

fn inside<'n, 'a>(node: &'n Node<'a>) -> &'n [Node<'a>] {
    if let Node::Element(_, children) = node { children } else { &[] }
}

/// The words of a line in which every one starts with `#`.
fn topics_of(nodes: &[Node]) -> Option<Vec<String>> {
    let mut words = Vec::new();
    for node in nodes {
        match node {
            Node::Text(text) => {
                for word in text.split_whitespace() {
                    words.push(word.strip_prefix('#').filter(|word| !word.is_empty())?.to_owned());
                }
            }
            Node::Break => {}
            _ => return None,
        }
    }
    (!words.is_empty()).then_some(words)
}

/// What is written `` `like` `this` ``, when there is nothing else.
fn names<'n>(nodes: &'n [Node]) -> Option<Vec<&'n str>> {
    let mut names = Vec::new();
    for node in nodes {
        match node {
            Node::Code(name) => names.push(name.as_str()),
            Node::Break => {}
            Node::Text(text) if text.trim().is_empty() => {}
            _ => return None,
        }
    }
    (!names.is_empty()).then_some(names)
}

fn is_fence(node: &Node, name: &str) -> bool {
    matches!(node, Node::Element(Tag::CodeBlock(CodeBlockKind::Fenced(language)), _) if **language == *name)
}

/// Whether what begins here is no part of the text before it.
fn stands_alone(nodes: &[Node]) -> bool {
    match &nodes[0] {
        Node::Rule | Node::Element(Tag::Heading { level: HeadingLevel::H1 | HeadingLevel::H2, .. }, _) => true,
        Node::Element(Tag::Table(_), rows) => is_rows(rows),
        node => is_fence(node, "console") || is_fence(node, "github") || project(nodes).is_some(),
    }
}

/// How many nodes belong to the project that begins here. It ends with its line of names, or
/// before the next heading.
fn project(nodes: &[Node]) -> Option<usize> {
    let [Node::Element(Tag::Heading { level: HeadingLevel::H3, .. }, title), rest @ ..] = nodes else { return None };
    let ends = |node: &Node| matches!(node, Node::Element(Tag::Heading { .. }, _) | Node::Rule) || is_fence(node, "github");
    let length = rest.iter().take_while(|node| !ends(node)).count();
    let named = rest[..length].iter().position(|node| matches!(node, Node::Element(Tag::Paragraph, children) if names(children).is_some()));
    let linked = matches!(title.as_slice(), [Node::Element(Tag::Link { .. }, _)]);
    match named {
        Some(at) => Some(at + 2),
        None => linked.then_some(length + 1),
    }
}

/// Whether a table has two columns and nothing in its heading.
fn is_rows(rows: &[Node]) -> bool {
    let head = rows.first().map(inside).unwrap_or_default();
    head.len() == 2 && head.iter().all(|cell| inside(cell).is_empty())
}

/// How many Chinese characters a name is as wide as.
fn width(name: &[Node]) -> f64 {
    let mut text = String::new();
    plain_into(&mut text, name);
    text.trim().chars().map(|c| if is_cjk(c) { 1.0 } else { 0.55 }).sum()
}

/// Tables have a heading in Markdown. Rows without one get an empty one. The list says for each
/// line of the result which line of the source it was.
fn complete(source: &str) -> (String, Vec<usize>) {
    let lines: Vec<&str> = source.lines().collect();
    let mut whole = String::with_capacity(source.len() + 64);
    let mut places = Vec::with_capacity(lines.len() + 9);
    let (mut fence, mut before) = (None, false);
    for (at, line) in lines.iter().enumerate() {
        let start = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|mark| start.starts_with(mark));
        fence = match (fence, mark) {
            (None, mark) => mark,
            (Some(open), Some(mark)) if open == mark => None,
            (open, _) => open,
        };
        let row = fence.is_none() && cells(line) > 0;
        if row && !before && !lines.get(at + 1).is_some_and(|next| is_ruler(next)) {
            let most = lines[at..].iter().map(|line| cells(line)).take_while(|cells| *cells > 0).max().unwrap_or(1);
            let indent = &line[..line.len() - start.len()];
            whole.push_str(&format!("{indent}|{}\n{indent}|{}\n", " |".repeat(most), "-|".repeat(most)));
            places.extend([at, at]);
        }
        before = row;
        whole.push_str(line);
        whole.push('\n');
        places.push(at);
    }
    places.push(lines.len());
    (whole, places)
}

/// How many cells there are in a line like `| 平台 | Linux |`. In others there is none.
fn cells(line: &str) -> usize {
    let line = line.trim();
    if !line.starts_with('|') || line.starts_with("||") {
        return 0;
    }
    let pipes = line.replace("\\\\", "").replace("\\|", "").matches('|').count();
    if line.ends_with('|') && !line.ends_with("\\|") { pipes - 1 } else { pipes }.saturating_sub(usize::from(pipes < 2))
}

fn is_ruler(line: &str) -> bool {
    line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t' | '\r'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Story {
        let github = |login: &str| (login == "octocat").then(|| "<p>8 個專案</p>".to_owned());
        Story::read(source, &Options { page: markdown::Options::default(), github: &github })
    }

    fn html(source: &str) -> String {
        read(source).html()
    }

    fn card(inside: &str) -> String {
        format!("<div class=\"card\">{inside}</div>")
    }

    fn prose(inside: &str) -> String {
        format!("<div class=\"card prose\">{inside}</div>")
    }

    #[test]
    fn begins_with_a_sentence_and_topics() {
        let story = read("# 喜歡動手做，也喜歡**寫程式**。\n\n#Rust #Linux\n#fcitx5\n\n你好\n\n## 關於我\n\n嗨 #1\n");
        assert_eq!(story.statement, "喜歡動手做，也喜歡寫程式。");
        assert_eq!(
            story.html(),
            "<p class=\"statement\"><span>喜歡動手做，</span><span>也喜歡寫程式。</span></p>\
             <p class=\"words\"><span>#Rust</span><span>#Linux</span><span>#fcitx5</span></p>"
                .to_owned()
                + &prose("<p>你好</p>")
                + "<h2 id=\"關於我\">關於我</h2>"
                + &prose("<p>嗨 #1</p>")
        );
        assert_eq!(story.titles(), ["關於我", "喜歡動手做，也喜歡寫程式。"]);
        assert_eq!(html("# 一<br>二"), "<p class=\"statement\"><span>一</span><span>二</span></p>");
        assert!(html(&format!("# {}", "長".repeat(LONG + 1))).starts_with("<p class=\"statement\" data-long><span>長"));
        assert_eq!(statement(" 一 \n\n二"), html("# 一<br>二"));
        assert_eq!((statement(" \n"), topics(&[])), (String::new(), String::new()));
    }

    #[test]
    fn text_goes_together_until_something_else_begins() {
        assert_eq!(html("一\n\n二\n\n### 三\n\n四"), prose("<p>一</p><p>二</p><h2 id=\"三\">三</h2><p>四</p>"));
        assert_eq!(
            html("一\n\n---\n\n二\n\n#a\n\n三"),
            prose("<p>一</p>") + &prose("<p>二</p><p class=\"words\"><span>#a</span></p><p>三</p>")
        );
        assert_eq!(html("一\n\n| a | b |\n\n二").matches("class=\"card").count(), 3);
        assert_eq!(html("---\n\n<!-- 空的 -->\n\n---"), "", "no frame around nothing");
    }

    #[test]
    fn rows_need_no_heading() {
        let row = |name: &str, what: &str| format!("<div><dt>{name}</dt><dd>{what}</dd></div>");
        let rows = card(&format!("<dl class=\"rows\">{}{}</dl>", row("平台", "Arch <strong>Linux</strong>"), row("語言", "a | b")));
        assert_eq!(html("| 平台 | Arch **Linux** |\n| 語言 | a \\| b |"), rows);
        assert_eq!(html("| | |\n|---|---|\n| 平台 | Arch **Linux** |\n| 語言 | a \\| b |"), rows, "as GitHub wants it");
        assert_eq!(html("| 平台 | Arch **Linux**\n| 語言 | a \\| b"), rows);
        assert_eq!(
            html("| 語言 | `Rust` `C++` |"),
            card(&format!("<dl class=\"rows\">{}</dl>", row("語言", "<ul class=\"kit\"><li>Rust</li><li>C++</li></ul>")))
        );
        assert!(html("| New-Year-countdown | 倒數 |").contains("<dl class=\"rows wide\">"));
        assert!(html("| a | b |\n|---|---|\n| c | d |").contains("<th>a</th>"));
        assert!(!html("| a | b | c |").contains("<th>"), "three columns are a table");
        assert_eq!(html("|"), prose("<p>|</p>"));
        assert!(html("```text\n| a | b |\n```").contains("<code>| a | b |</code>"));
    }

    #[test]
    fn projects() {
        let project = |name: &str, kit: &str| {
            format!(
                "<article class=\"card\"><h3 id=\"{0}\"><a href=\"/{0}\">{0}</a></h3><p>說明</p><ul class=\"kit\">{kit}</ul></article>",
                name
            )
        };
        let source = "## 專案\n\n### [a](/a)\n\n說明\n\n`Rust` `Qt 6`\n\n### [b](/b)\n說明\n\n`C`\n\n[全部](/)\n\n### 別的\n\n字";
        let expected = format!(
            "<h2 id=\"專案\">專案</h2><div class=\"projects\">{}{}</div>{}",
            project("a", "<li>Rust</li><li>Qt 6</li>"),
            project("b", "<li>C</li>"),
            prose("<p><a href=\"/\">全部</a></p><h3 id=\"別的\">別的</h3><p>字</p>")
        );
        assert_eq!(html(source), expected);
        let alone = html("# 我\n\n### [a](/a)\n\n| 名字 | 說明 |\n\n```github\noctocat\n```");
        assert!(alone.contains("<article class=\"card\"><h2 id=\"a\"><a href=\"/a\">a</a></h2><dl class=\"rows\">"), "{alone}");
        assert!(alone.ends_with("</dl></article></div><p>8 個專案</p>"), "{alone}");
    }

    #[test]
    fn a_terminal_knows_when_its_lines_come() {
        assert_eq!(
            html("```console\n$ whoami\nbaihu\na  <b>\n$\n```"),
            card(
                "<pre class=\"shell\"><span style=\"--at:0.35s;--keys:6\"><i>$</i> <b>whoami</b>\n</span>\
                 <span style=\"--at:0.87s\">baihu\n</span><span style=\"--at:0.94s\">a  &lt;b&gt;\n</span>\
                 <button class=\"terminal\" type=\"button\" style=\"--at:1.36s\" aria-label=\"開啟終端機\"><i>$</i> <b></b></button></pre>"
            )
        );
    }

    #[test]
    fn asks_about_accounts() {
        let story = read("## GitHub\n\n```github\n@octocat\n```\n\n```github\nnobody\n<b>\n```");
        assert_eq!(story.accounts, ["octocat", "nobody"]);
        assert_eq!(story.html(), "<h2 id=\"github\">GitHub</h2><p>8 個專案</p>");
    }

    #[test]
    fn html_goes_through_and_stays_in_its_place() {
        assert_eq!(
            html("<div align=\"center\">\n\n**粗**\n\n</div>\n\n字"),
            prose("<div align=\"center\">\n<p><strong>粗</strong></p></div>\n<p>字</p>")
        );
        assert_eq!(html("a <kbd>Ctrl</kbd> b</p></div>"), prose("<p>a <kbd>Ctrl</kbd> b</p>"));
        assert_eq!(html("<b>沒關"), prose("<p><b>沒關</b></p>"));
        assert_eq!(html("字 <!-- 看不到 -->"), prose("<p>字 </p>"));
        assert_eq!(html("<!--\n## 舊的\n\n字\n-->"), "");
        assert_eq!(html("<script>alert(1)</script>\n\n<a href=\"javascript:alert(1)\" onclick=\"x\">字</a>"), prose("\n<p><a>字</a></p>"));
        let open = html("## 一\n\n<details><summary>更多</summary>\n\n## 二\n\n### [a](/a)\n\n字");
        assert_eq!(open.matches("class=\"card").count(), 1, "nothing in there leaves it: {open}");
        assert!(open.ends_with("<p>字</p></details></div>"), "{open}");
        assert!(!html("字\n\n</section></main>").contains("</main>"));
    }

    #[test]
    fn every_piece_knows_its_line() {
        let story = read("# 一\n\n| a | b |\n\n字\n\n## 二\n\n| c | d |\n| e | f |\n\n## 三\n字[^1]\n\n[^1]: 註");
        let lines: Vec<usize> = story.blocks.iter().map(|block| block.line).collect();
        assert_eq!(lines, [0, 2, 4, 6, 8, 11, 12, 14]);
        assert_eq!(read("").blocks, []);
    }
}
