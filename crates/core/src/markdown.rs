//! Markdown for articles and the editor's preview: GitHub's flavour plus `||spoilers||`,
//! single line breaks kept, bare links made clickable and raw HTML left out.

use crate::highlight::highlight;
use crate::text::{escape, escape_into, is_cjk, is_cjk_punctuation, shorten, squeeze};
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, Options as Extensions, Parser, Tag};
use std::borrow::Cow;

/// Size and smaller versions of an uploaded picture, when the caller knows them.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub src: String,
    pub srcset: String,
    pub width: u32,
    pub height: u32,
}

pub struct Options<'a> {
    /// Address of this site; links to it open in the same tab.
    pub site: &'a str,
    pub picture: &'a dyn Fn(&str) -> Option<Picture>,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self { site: "", picture: &|_| None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub html: String,
    pub headings: Vec<Heading>,
    /// What the lines of a profile are about.
    pub terms: Vec<String>,
}

/// One top-level element of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// The line of the source it starts on, counted from 0.
    pub line: usize,
    pub html: String,
}

#[derive(Debug)]
enum Node<'a> {
    Text(String),
    Code(String),
    Break,
    Rule,
    Check(bool),
    Note(String),
    Spoiler(Vec<Node<'a>>),
    Element(Tag<'a>, Vec<Node<'a>>),
}

/// The longest term of a profile. A Chinese character is as wide as two letters.
const TERM: usize = 16;
const SPOILER: &str = "||";
const MASK: &str = "▒▒▒";
/// Counts as white space to the parser and is taken out again afterwards; see `ease_emphasis`.
const SENTINEL: char = '\u{205f}';

pub fn render(source: &str, options: &Options) -> Page {
    let eased = ease_emphasis(source);
    let nodes = parse(&eased);
    let mut writer = Writer::new(options, &nodes);
    writer.blocks(&nodes);
    writer.footnotes(&nodes);
    writer.page
}

/// A text in which people introduce themselves. If several lines begin like `暱稱：baihu`, those
/// become terms, each with what is said about it. Everything else looks the way it does elsewhere.
pub fn profile(source: &str, options: &Options) -> Page {
    let eased = ease_emphasis(source);
    let nodes = parse(&eased);
    let mut writer = Writer::new(options, &nodes);
    let paragraphs: Vec<Vec<Line>> =
        nodes.iter().map(|node| if let Node::Element(Tag::Paragraph, children) = node { lines(children) } else { Vec::new() }).collect();
    let several = paragraphs.iter().flatten().filter(|line| line.about.is_some()).count() > 1;
    for (node, lines) in nodes.iter().zip(&paragraphs) {
        if several && lines.iter().any(|line| line.about.is_some()) { writer.terms(lines) } else { writer.node(node) }
    }
    writer.footnotes(&nodes);
    writer.page
}

/// The same HTML in pieces, so that an editor can exchange only what changed and knows which
/// line belongs to which piece.
pub fn blocks(source: &str, options: &Options) -> Vec<Block> {
    let eased = ease_emphasis(source);
    let (nodes, starts) = parse_with_starts(&eased);
    let mut writer = Writer::new(options, &nodes);
    let mut blocks = Vec::new();
    let (mut line, mut counted) = (0, 0);
    for (node, start) in nodes.iter().zip(starts) {
        line += eased[counted..start].matches('\n').count();
        counted = start;
        writer.node(node);
        blocks.push(Block { line, html: std::mem::take(&mut writer.page.html) });
    }
    writer.footnotes(&nodes);
    blocks.push(Block { line: source.matches('\n').count(), html: writer.page.html });
    blocks.retain(|block| !block.html.is_empty());
    blocks
}

/// The text without formatting, one line per block, spoilers masked and code blocks left out.
pub fn plain(source: &str) -> String {
    let eased = ease_emphasis(source);
    let mut out = String::new();
    plain_into(&mut out, &parse(&eased));
    out.lines().map(squeeze).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The beginning of the running text. Headings, lists and tables are left out, because they make
/// no sense away from their place.
pub fn excerpt(source: &str, limit: usize) -> String {
    let eased = ease_emphasis(source);
    let mut text = String::new();
    for node in &parse(&eased) {
        if let Node::Element(Tag::Paragraph, children) = node {
            plain_into(&mut text, children);
            text.push('\n');
        }
    }
    if text.trim().is_empty() {
        text = plain(source);
    }
    shorten(&squeeze(&text), limit)
}

/// Names of the uploaded files a text refers to.
pub fn uploads(source: &str) -> Vec<&str> {
    source
        .match_indices("/uploads/")
        .map(|(at, prefix)| {
            let rest = &source[at + prefix.len()..];
            &rest[..rest.find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '.')).unwrap_or(rest.len())]
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// CommonMark does not close `**重點：**內容`, because punctuation comes before the stars and a
/// letter after them. Chinese has no space there, so an invisible one is put in for the parser.
fn ease_emphasis(source: &str) -> Cow<'_, str> {
    if !source.contains("**") && !source.contains("~~") {
        return Cow::Borrowed(source);
    }
    let punctuation = |c: char| c.is_ascii_punctuation() || is_cjk_punctuation(c);
    let mut out = String::with_capacity(source.len() + 16);
    let mut fence: Option<&str> = None;
    let mut open = [false; 2];
    for line in source.split_inclusive('\n') {
        let start = line.trim_start();
        if let Some(mark) = ["```", "~~~"].into_iter().find(|mark| start.starts_with(mark)) {
            fence = match fence {
                None => Some(mark),
                Some(current) if current == mark => None,
                other => other,
            };
            out.push_str(line);
            continue;
        }
        if fence.is_some() {
            out.push_str(line);
            continue;
        }
        if start.is_empty() || start.starts_with(['#', '-', '+', '>', '|']) || start.starts_with(|c: char| c.is_ascii_digit()) {
            open = [false; 2];
        }
        let chars: Vec<char> = line.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let c = chars[at];
            let run = chars[at..].iter().take_while(|other| **other == c).count();
            match c {
                '\\' => {
                    out.push(c);
                    if let Some(next) = chars.get(at + 1) {
                        out.push(*next);
                    }
                    at += 2;
                }
                '`' => {
                    let closing = (at + run..chars.len()).find(|&end| {
                        chars[end] == '`' && chars[end - 1] != '`' && chars[end..].iter().take_while(|other| **other == '`').count() == run
                    });
                    let end = closing.map_or(at + run, |end| end + run);
                    out.extend(&chars[at..end]);
                    at = end;
                }
                '*' | '~' if run == 2 || (c == '*' && run == 3) => {
                    let before = if at == 0 { ' ' } else { chars[at - 1] };
                    let after = chars.get(at + run).copied().unwrap_or(' ');
                    let state = &mut open[usize::from(c == '~')];
                    let opens = !*state && !after.is_whitespace();
                    let closes = *state && !before.is_whitespace();
                    if opens && punctuation(after) && !before.is_whitespace() && !punctuation(before) {
                        out.push(SENTINEL);
                    }
                    out.extend(&chars[at..at + run]);
                    if closes && punctuation(before) && !after.is_whitespace() && !punctuation(after) {
                        out.push(SENTINEL);
                    }
                    if opens || closes {
                        *state = !*state;
                    }
                    at += run;
                }
                _ => {
                    out.extend(&chars[at..at + run]);
                    at += run;
                }
            }
        }
    }
    Cow::Owned(out)
}

fn parse(source: &str) -> Vec<Node<'_>> {
    parse_with_starts(source).0
}

/// Also says where each of the top-level nodes starts.
fn parse_with_starts(source: &str) -> (Vec<Node<'_>>, Vec<usize>) {
    let extensions = Extensions::ENABLE_TABLES
        | Extensions::ENABLE_STRIKETHROUGH
        | Extensions::ENABLE_TASKLISTS
        | Extensions::ENABLE_FOOTNOTES
        | Extensions::ENABLE_GFM;
    let mut stack: Vec<(Option<Tag>, Vec<Node>)> = vec![(None, Vec::new())];
    let mut starts = Vec::new();
    for (event, place) in Parser::new_ext(source, extensions).into_offset_iter() {
        let node = match event {
            Event::Start(tag) => {
                stack.push((Some(tag), Vec::new()));
                continue;
            }
            Event::End(_) => {
                let Some((Some(tag), children)) = stack.pop() else { continue };
                if matches!(tag, Tag::HtmlBlock) {
                    continue;
                }
                Node::Element(tag, pair_spoilers(children))
            }
            Event::Text(text) => {
                let text = text.replace(SENTINEL, "");
                let siblings = &mut stack.last_mut().expect("the root is never popped").1;
                if let Some(Node::Text(last)) = siblings.last_mut() {
                    last.push_str(&text);
                    continue;
                }
                Node::Text(text)
            }
            Event::Code(code) => Node::Code(code.into_string()),
            Event::SoftBreak | Event::HardBreak => Node::Break,
            Event::InlineHtml(html) if html.to_ascii_lowercase().starts_with("<br") => Node::Break,
            Event::Rule => Node::Rule,
            Event::TaskListMarker(done) => Node::Check(done),
            Event::FootnoteReference(label) => Node::Note(label.into_string()),
            Event::Html(_) | Event::InlineHtml(_) | Event::InlineMath(_) | Event::DisplayMath(_) => continue,
        };
        if stack.len() == 1 {
            starts.push(place.start);
        }
        stack.last_mut().expect("the root is never popped").1.push(node);
    }
    (stack.pop().map(|(_, nodes)| nodes).unwrap_or_default(), starts)
}

/// Turns `||…||` into spoilers. The two markers may have formatting or line breaks between
/// them, as long as both are in the same paragraph, list item or table cell.
fn pair_spoilers(children: Vec<Node>) -> Vec<Node> {
    fn push<'a>(target: &mut Vec<Node<'a>>, node: Node<'a>) {
        match (target.last_mut(), node) {
            (Some(Node::Text(last)), Node::Text(text)) => last.push_str(&text),
            (_, node) => target.push(node),
        }
    }
    if !children.iter().any(|node| matches!(node, Node::Text(text) if text.contains(SPOILER))) {
        return children;
    }
    let mut done = Vec::new();
    let mut open: Option<Vec<Node>> = None;
    for child in children {
        let Node::Text(text) = child else {
            push(open.as_mut().unwrap_or(&mut done), child);
            continue;
        };
        for (index, part) in text.split(SPOILER).enumerate() {
            if index > 0 {
                open = match open.take() {
                    None => Some(Vec::new()),
                    Some(inside) if inside.is_empty() => {
                        push(&mut done, Node::Text("||||".into()));
                        None
                    }
                    Some(inside) => {
                        push(&mut done, Node::Spoiler(inside));
                        None
                    }
                };
            }
            if !part.is_empty() {
                push(open.as_mut().unwrap_or(&mut done), Node::Text(part.into()));
            }
        }
    }
    // A marker without a partner is ordinary text.
    if let Some(rest) = open {
        push(&mut done, Node::Text(SPOILER.into()));
        rest.into_iter().for_each(|node| push(&mut done, node));
    }
    done
}

fn plain_into(out: &mut String, nodes: &[Node]) {
    for node in nodes {
        match node {
            Node::Text(text) | Node::Code(text) => out.push_str(text),
            Node::Break | Node::Rule => out.push('\n'),
            Node::Spoiler(_) => out.push_str(MASK),
            Node::Check(_) | Node::Note(_) => {}
            Node::Element(tag, children) => match tag {
                Tag::CodeBlock(_) | Tag::Image { .. } => {}
                Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } => plain_into(out, children),
                Tag::TableCell => {
                    plain_into(out, children);
                    out.push(' ');
                }
                _ => {
                    out.push('\n');
                    plain_into(out, children);
                    out.push('\n');
                }
            },
        }
    }
}

/// Only addresses that cannot run scripts.
fn safe_url(url: &str) -> bool {
    let scheme = url.split(['/', '?', '#']).next().unwrap_or("");
    match scheme.split_once(':') {
        None => true,
        Some((scheme, _)) => matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "mailto" | "tel"),
    }
}

/// Finds the next bare link in a text: where it starts and ends, and whether `https://` is missing.
fn next_link(text: &str) -> Option<(usize, usize, bool)> {
    let mut from = 0;
    loop {
        let rest = &text[from..];
        let (at, bare) =
            ["https://", "http://", "www."].into_iter().filter_map(|prefix| rest.find(prefix).map(|at| (at, prefix == "www."))).min()?;
        let start = from + at;
        let link = &text[start..];
        let mut end = link.find(|c: char| c.is_whitespace() || c == '<' || c == '"' || is_cjk_punctuation(c)).unwrap_or(link.len());
        while let Some(last) = link[..end].chars().next_back() {
            let unbalanced = last == ')' && link[..end].matches(')').count() > link[..end].matches('(').count();
            if !unbalanced && !matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~') {
                break;
            }
            end -= last.len_utf8();
        }
        let glued = text[..start].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric());
        let host = link[..end].trim_start_matches("https://").trim_start_matches("http://");
        if !glued && host.contains('.') && !host.starts_with('.') {
            return Some((start, start + end, bare));
        }
        from = start + 4;
    }
}

struct Writer<'a> {
    options: &'a Options<'a>,
    page: Page,
    /// Labels of footnotes, in the order they are first mentioned.
    notes: Vec<String>,
    in_link: bool,
    /// The highest heading level in this text.
    top: u8,
}

impl<'a> Writer<'a> {
    fn new(options: &'a Options<'a>, nodes: &[Node]) -> Self {
        Self { options, page: Page::default(), notes: Vec::new(), in_link: false, top: top_heading(nodes).unwrap_or(1) }
    }

    fn push(&mut self, html: &str) {
        self.page.html.push_str(html);
    }

    fn text(&mut self, text: &str) {
        let mut rest = text;
        while !self.in_link {
            let Some((start, end, bare)) = next_link(rest) else { break };
            escape_into(&mut self.page.html, &rest[..start]);
            let shown = &rest[start..end];
            let url = if bare { format!("https://{shown}") } else { shown.to_owned() };
            self.open_link(&url, "");
            escape_into(&mut self.page.html, shown);
            self.push("</a>");
            rest = &rest[end..];
        }
        escape_into(&mut self.page.html, rest);
    }

    fn open_link(&mut self, url: &str, title: &str) {
        let site = self.options.site;
        let local =
            if site.is_empty() { None } else { url.strip_prefix(site).filter(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#'])) };
        let url = local.map_or(url, |rest| if rest.is_empty() { "/" } else { rest });
        self.push("<a href=\"");
        escape_into(&mut self.page.html, url);
        self.push("\"");
        if !title.is_empty() {
            self.push(" title=\"");
            escape_into(&mut self.page.html, title);
            self.push("\"");
        }
        if url.contains("://") || url.starts_with("//") {
            self.push(" target=\"_blank\" rel=\"noopener\"");
        }
        self.push(">");
    }

    fn picture(&mut self, url: &str, alt: &str) {
        let known = (self.options.picture)(url);
        if known.is_none() && url.starts_with("uploading-") {
            self.push("<span class=\"uploading\">圖片上傳中…</span>");
            return;
        }
        if !safe_url(url) {
            return;
        }
        let picture = known.unwrap_or(Picture { src: url.to_owned(), ..Picture::default() });
        let mut tag = format!("<img src=\"{}\" alt=\"{}\" loading=\"lazy\" decoding=\"async\"", escape(&picture.src), escape(alt));
        if picture.width > 0 {
            tag.push_str(&format!(" width=\"{}\" height=\"{}\"", picture.width, picture.height));
        }
        if !picture.srcset.is_empty() {
            tag.push_str(&format!(" srcset=\"{}\" sizes=\"(min-width: 60em) 46em, 94vw\"", escape(&picture.srcset)));
        }
        tag.push('>');
        self.push(&tag);
    }

    fn blocks(&mut self, nodes: &[Node]) {
        for node in nodes {
            self.node(node);
        }
    }

    fn wrapped(&mut self, tag: &str, children: &[Node]) {
        self.push(&format!("<{tag}>"));
        self.blocks(children);
        self.push(&format!("</{tag}>"));
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Text(text) => self.text(text),
            Node::Code(code) => {
                self.push("<code>");
                escape_into(&mut self.page.html, code);
                self.push("</code>");
            }
            Node::Break => self.push("<br>"),
            Node::Rule => self.push("<hr>"),
            Node::Check(done) => {
                self.push(if *done { "<input type=\"checkbox\" disabled checked>" } else { "<input type=\"checkbox\" disabled>" })
            }
            Node::Note(label) => {
                let known = self.notes.iter().position(|other| other == label);
                let number = known.unwrap_or_else(|| {
                    self.notes.push(label.clone());
                    self.notes.len() - 1
                }) + 1;
                self.push(&format!("<sup id=\"ref-{number}\"><a href=\"#note-{number}\">{number}</a></sup>"));
            }
            Node::Spoiler(children) => {
                self.push("<span class=\"spoiler\" data-nosnippet role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-label=\"顯示暴雷內容\"><span>");
                self.blocks(children);
                self.push("</span></span>");
            }
            Node::Element(tag, children) => self.element(tag, children),
        }
    }

    /// The lines from the first term on are a list. One without a term belongs to the one before.
    fn terms(&mut self, lines: &[Line]) {
        let (before, list) = lines.split_at(lines.iter().position(|line| line.about.is_some()).unwrap_or(lines.len()));
        if !before.is_empty() {
            self.push("<p>");
            self.lines(before);
            self.push("</p>");
        }
        self.push("<dl>");
        for said in list.chunk_by(|_, next| next.about.is_none()) {
            let about = said[0].about.unwrap_or_default();
            // Two or three characters are set as wide as four, as on a certificate.
            self.push(match about.chars().count() {
                2 if about.chars().all(is_cjk) => "<div><dt class=\"two\">",
                3 if about.chars().all(is_cjk) => "<div><dt class=\"three\">",
                _ => "<div><dt>",
            });
            escape_into(&mut self.page.html, about);
            self.push("</dt><dd>");
            self.lines(if said[0].is_empty() { &said[1..] } else { said });
            self.push("</dd></div>");
            self.page.terms.push(about.to_owned());
        }
        self.push("</dl>");
    }

    fn lines(&mut self, lines: &[Line]) {
        for (index, line) in lines.iter().enumerate() {
            self.push(if index == 0 { "" } else { "<br>" });
            self.text(line.first);
            self.blocks(line.rest);
        }
    }

    fn element(&mut self, tag: &Tag, children: &[Node]) {
        match tag {
            Tag::Paragraph
                if !children.is_empty()
                    && children.iter().all(|node| matches!(node, Node::Element(Tag::Image { .. }, _) | Node::Break)) =>
            {
                for child in children {
                    if let Node::Element(Tag::Image { dest_url, .. }, inside) = child {
                        let mut alt = String::new();
                        plain_into(&mut alt, inside);
                        self.push("<figure>");
                        self.picture(dest_url, &alt);
                        if !alt.trim().is_empty() {
                            self.push(&format!("<figcaption>{}</figcaption>", escape(alt.trim())));
                        }
                        self.push("</figure>");
                    }
                }
            }
            Tag::Paragraph => self.wrapped("p", children),
            Tag::Heading { level, .. } => self.heading(*level as u8, children),
            Tag::BlockQuote(kind) => {
                let label = kind.map(|kind| match kind {
                    BlockQuoteKind::Note => "附註",
                    BlockQuoteKind::Tip => "提示",
                    BlockQuoteKind::Important => "重要",
                    BlockQuoteKind::Warning => "注意",
                    BlockQuoteKind::Caution => "小心",
                });
                self.push("<blockquote>");
                if let Some(label) = label {
                    self.push(&format!("<p><strong>{label}</strong></p>"));
                }
                self.blocks(children);
                self.push("</blockquote>");
            }
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next().unwrap_or("").to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                for child in children {
                    if let Node::Text(text) = child {
                        code.push_str(text);
                    }
                }
                self.push(&format!("<pre data-language=\"{}\"><code>", escape(&language)));
                self.push(&highlight(code.trim_end_matches('\n'), &language));
                self.push("</code></pre>");
            }
            Tag::List(start) => {
                let tasks = children.iter().any(|item| matches!(item, Node::Element(Tag::Item, inside) if has_check(inside)));
                let class = if tasks { " class=\"tasks\"" } else { "" };
                match start {
                    Some(1) => self.push(&format!("<ol{class}>")),
                    Some(first) => self.push(&format!("<ol{class} start=\"{first}\">")),
                    None => self.push(&format!("<ul{class}>")),
                }
                self.blocks(children);
                self.push(if start.is_some() { "</ol>" } else { "</ul>" });
            }
            Tag::Item => self.wrapped("li", children),
            Tag::Table(alignments) => self.table(alignments, children),
            Tag::Emphasis => self.wrapped("em", children),
            Tag::Strong => self.wrapped("strong", children),
            Tag::Strikethrough => self.wrapped("del", children),
            Tag::Link { dest_url, title, link_type, .. } => {
                let url =
                    if matches!(link_type, pulldown_cmark::LinkType::Email) { format!("mailto:{dest_url}") } else { dest_url.to_string() };
                if self.in_link || !safe_url(&url) {
                    self.blocks(children);
                    return;
                }
                self.open_link(&url, title);
                self.in_link = true;
                self.blocks(children);
                self.in_link = false;
                self.push("</a>");
            }
            Tag::Image { dest_url, .. } => {
                let mut alt = String::new();
                plain_into(&mut alt, children);
                self.picture(dest_url, alt.trim());
            }
            // Printed at the end, by `footnotes`.
            Tag::FootnoteDefinition(_) => {}
            _ => self.blocks(children),
        }
    }

    /// The page title is the only `h1`, so the highest heading of a text becomes `h2`, whether
    /// it was written with one `#` or with three.
    fn heading(&mut self, level: u8, children: &[Node]) {
        let mut text = String::new();
        plain_into(&mut text, children);
        let text = squeeze(&text);
        let mut id: String = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .take(60)
            .collect();
        if id.is_empty() {
            id = "section".into();
        }
        let taken = |id: &str| self.page.headings.iter().any(|heading| heading.id == id);
        if taken(&id) {
            let number = (2..).find(|number| !taken(&format!("{id}-{number}"))).unwrap_or(0);
            id = format!("{id}-{number}");
        }
        let shown = (level - self.top + 2).min(6);
        self.push(&format!("<h{shown} id=\"{}\">", escape(&id)));
        self.blocks(children);
        self.push(&format!("</h{shown}>"));
        self.page.headings.push(Heading { level: shown, id, text });
    }

    fn table(&mut self, alignments: &[Alignment], rows: &[Node]) {
        self.push("<div class=\"table\" role=\"region\" aria-label=\"表格\" tabindex=\"0\"><table>");
        for (index, row) in rows.iter().enumerate() {
            let Node::Element(tag, cells) = row else { continue };
            let head = matches!(tag, Tag::TableHead);
            self.push(if head { "<thead><tr>" } else { "<tr>" });
            for (column, cell) in cells.iter().enumerate() {
                let Node::Element(_, inside) = cell else { continue };
                let name = if head { "th" } else { "td" };
                let align = match alignments.get(column) {
                    Some(Alignment::Center) => " class=\"center\"",
                    Some(Alignment::Right) => " class=\"right\"",
                    _ => "",
                };
                self.push(&format!("<{name}{align}>"));
                self.blocks(inside);
                self.push(&format!("</{name}>"));
            }
            self.push("</tr>");
            if head {
                self.push("</thead><tbody>");
            }
            if index + 1 == rows.len() {
                self.push("</tbody>");
            }
        }
        self.push("</table></div>");
    }

    fn footnotes(&mut self, nodes: &[Node]) {
        if self.notes.is_empty() {
            return;
        }
        self.push("<section class=\"notes\" aria-label=\"註腳\"><ol>");
        let mut index = 0;
        // A footnote can mention another one, so the list may grow while it is printed.
        while index < self.notes.len() {
            let label = self.notes[index].clone();
            index += 1;
            self.push(&format!("<li id=\"note-{index}\">"));
            let definition = nodes.iter().find_map(|node| match node {
                Node::Element(Tag::FootnoteDefinition(name), inside) if **name == *label => Some(inside),
                _ => None,
            });
            if let Some(inside) = definition {
                self.blocks(inside);
            }
            let back = format!(" <a href=\"#ref-{index}\" aria-label=\"回到內文\">↩\u{fe0e}</a>");
            if self.page.html.ends_with("</p>") {
                self.page.html.truncate(self.page.html.len() - "</p>".len());
                self.push(&format!("{back}</p></li>"));
            } else {
                self.push(&format!("{back}</li>"));
            }
        }
        self.push("</ol></section>");
    }
}

/// A line of a profile.
struct Line<'n> {
    about: Option<&'n str>,
    /// What the line says: the rest of the text the term was in, and everything after it.
    first: &'n str,
    rest: &'n [Node<'n>],
}

impl Line<'_> {
    fn is_empty(&self) -> bool {
        self.first.is_empty() && self.rest.is_empty()
    }
}

fn lines<'n>(paragraph: &'n [Node<'n>]) -> Vec<Line<'n>> {
    let mut lines: Vec<Line> = Vec::new();
    // Backwards, because a term that nothing is said about needs a line below it.
    for nodes in paragraph.split(|node| matches!(node, Node::Break)).rev() {
        let said_below = lines.last().is_some_and(|below| below.about.is_none());
        let line = term(nodes).filter(|line| said_below || !line.is_empty());
        lines.push(line.unwrap_or(Line { about: None, first: "", rest: nodes }));
    }
    lines.reverse();
    lines
}

/// A line that begins with a term and a colon.
fn term<'n>(line: &'n [Node<'n>]) -> Option<Line<'n>> {
    let (about, first, rest) = match line {
        [Node::Text(text), rest @ ..] => {
            let (about, said) = text.split_once(['：', ':'])?;
            // No address, and no time of the day.
            let clear = text[about.len()..].starts_with('：') || said.is_empty() || said.starts_with(char::is_whitespace);
            (about, if clear { said } else { return None }, rest)
        }
        [Node::Element(Tag::Strong | Tag::Emphasis, inside), rest @ ..] => match (inside.as_slice(), rest) {
            ([Node::Text(about)], _) if about.ends_with(['：', ':']) => (about.trim_end_matches(['：', ':']), "", rest),
            ([Node::Text(about)], [Node::Text(said), rest @ ..]) => (about.as_str(), said.trim_start().strip_prefix(['：', ':'])?, rest),
            _ => return None,
        },
        _ => return None,
    };
    let about = about.trim();
    let width: usize = about.chars().map(|c| if is_cjk(c) { 2 } else { 1 }).sum();
    let word = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '.' | '/' | '&' | '\'' | '・');
    ((1..=TERM).contains(&width) && about.chars().all(word)).then(|| Line { about: Some(about), first: first.trim_start(), rest })
}

fn top_heading(nodes: &[Node]) -> Option<u8> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Element(Tag::Heading { level, .. }, _) => Some(*level as u8),
            Node::Element(_, inside) => top_heading(inside),
            _ => None,
        })
        .min()
}

fn has_check(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Check(_) => true,
        Node::Element(Tag::Paragraph, inside) => has_check(inside),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(source: &str) -> String {
        render(source, &Options::default()).html
    }

    fn spoiler(inside: &str) -> String {
        format!(
            "<span class=\"spoiler\" data-nosnippet role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-label=\"顯示暴雷內容\"><span>{inside}</span></span>"
        )
    }

    #[test]
    fn spoilers() {
        assert_eq!(html("劇情 ||主角其實是||。"), format!("<p>劇情 {}。</p>", spoiler("主角其實是")));
        assert_eq!(html("||**粗** 和 ~~刪~~||"), format!("<p>{}</p>", spoiler("<strong>粗</strong> 和 <del>刪</del>")));
        assert_eq!(html("||一\n二||"), format!("<p>{}</p>", spoiler("一<br>二")));
        assert_eq!(html("**||重||**"), format!("<p><strong>{}</strong></p>", spoiler("重")));
        assert_eq!(html("a || b"), "<p>a || b</p>");
        assert_eq!(html("||||"), "<p>||||</p>");
        assert_eq!(html("||a|| b || c"), format!("<p>{} b || c</p>", spoiler("a")));
        assert_eq!(html("`||a||`"), "<p><code>||a||</code></p>");
    }

    #[test]
    fn spoilers_in_tables_are_escaped() {
        let out = html("| 項目 | 內容 |\n| --- | :-: |\n| 結局 | \\|\\|他贏了\\|\\| |");
        assert!(out.contains(&format!("<td class=\"center\">{}</td>", spoiler("他贏了"))), "{out}");
        assert!(out.contains("<thead><tr><th>項目</th>"));
        assert!(out.ends_with("</tr></tbody></table></div>"));
    }

    #[test]
    fn bold_next_to_chinese_punctuation() {
        assert_eq!(html("**重點：**內容"), "<p><strong>重點：</strong>內容</p>");
        assert_eq!(html("他說**「你好」**就走了"), "<p>他說<strong>「你好」</strong>就走了</p>");
        assert_eq!(html("成長**100%**的人"), "<p>成長<strong>100%</strong>的人</p>");
        assert_eq!(html("**重點**，還有**這個**。"), "<p><strong>重點</strong>，還有<strong>這個</strong>。</p>");
        assert_eq!(html("`a**：**b` 2 ** 3"), "<p><code>a**：**b</code> 2 ** 3</p>");
        assert_eq!(html("```\n**重點：**內容\n```"), "<pre data-language=\"\"><code>**重點：**內容</code></pre>");
    }

    #[test]
    fn links() {
        assert_eq!(
            html("看 https://example.com/a_b。"),
            "<p>看 <a href=\"https://example.com/a_b\" target=\"_blank\" rel=\"noopener\">https://example.com/a_b</a>。</p>"
        );
        assert_eq!(
            html("(www.example.com)"),
            "<p>(<a href=\"https://www.example.com\" target=\"_blank\" rel=\"noopener\">www.example.com</a>)</p>"
        );
        assert_eq!(html("[壞](javascript:alert(1))"), "<p>壞</p>");
        assert_eq!(html("[壞](JaVaScRiPt:alert(1)) https://"), "<p>壞 https://</p>");
        assert_eq!(html("[文](/blog)"), "<p><a href=\"/blog\">文</a></p>");
        let options = Options { site: "https://baihu-tw.com", ..Options::default() };
        assert_eq!(render("https://baihu-tw.com/about", &options).html, "<p><a href=\"/about\">https://baihu-tw.com/about</a></p>");
        assert!(render("https://baihu-tw.com.evil.example/", &options).html.contains("target=\"_blank\""));
    }

    #[test]
    fn raw_html_is_left_out() {
        assert_eq!(html("a <script>alert(1)</script> b"), "<p>a alert(1) b</p>");
        assert_eq!(html("<div onclick=x>hi</div>"), "");
        assert_eq!(html("一<br>二"), "<p>一<br>二</p>");
        assert_eq!(html("a < b & \"c\""), "<p>a &lt; b &amp; &quot;c&quot;</p>");
        assert_eq!(html("![x](javascript:alert(1))"), "<figure><figcaption>x</figcaption></figure>");
    }

    #[test]
    fn pictures() {
        assert_eq!(
            html("![桌面](/uploads/a.webp)"),
            "<figure><img src=\"/uploads/a.webp\" alt=\"桌面\" loading=\"lazy\" decoding=\"async\"><figcaption>桌面</figcaption></figure>"
        );
        assert!(html("![](uploading-abc)").contains("圖片上傳中"));
        let picture = |_: &str| Some(Picture { src: "/b".into(), srcset: "/b 1x".into(), width: 4, height: 3 });
        let out = render("字 ![](/uploads/a) 字", &Options { site: "", picture: &picture }).html;
        assert!(out.contains("width=\"4\" height=\"3\" srcset=\"/b 1x\""), "{out}");
    }

    #[test]
    fn headings_have_ids() {
        let page = render("# 為什麼 Rust？\n\n## 為什麼 Rust\n\n### !!!", &Options::default());
        let ids: Vec<_> = page.headings.iter().map(|h| (h.level, h.id.as_str(), h.text.as_str())).collect();
        assert_eq!(ids, [(2, "為什麼-rust", "為什麼 Rust？"), (3, "為什麼-rust-2", "為什麼 Rust"), (4, "section", "!!!")]);
    }

    #[test]
    fn the_highest_heading_is_always_level_two() {
        let levels = |source: &str| render(source, &Options::default()).headings.iter().map(|h| h.level).collect::<Vec<_>>();
        assert_eq!(levels("### 一\n\n#### 二\n\n### 三"), [2, 3, 2]);
        assert_eq!(levels("## 一\n\n# 二"), [3, 2]);
        assert_eq!(levels("> ## 一\n\n###### 二"), [2, 6]);
    }

    #[test]
    fn lists_tasks_and_notes() {
        assert_eq!(
            html("- [x] 好\n- [ ] 還沒"),
            "<ul class=\"tasks\"><li><input type=\"checkbox\" disabled checked>好</li><li><input type=\"checkbox\" disabled>還沒</li></ul>"
        );
        assert_eq!(html("3. a\n4. b"), "<ol start=\"3\"><li>a</li><li>b</li></ol>");
        let out = html("字[^a]\n\n[^a]: 註解");
        assert!(out.contains("<sup id=\"ref-1\">") && out.contains("<li id=\"note-1\"><p>註解 <a href=\"#ref-1\""), "{out}");
    }

    #[test]
    fn profiles() {
        let profile = |source: &str| profile(source, &Options::default());
        let page =
            profile("暱稱：baihu、白狐\n興趣：玩遊戲、||~~你~~||\n\n115 HCSH -> ~~真國立大學~~ FJU\n\n座標：新莊\n唯一信仰：ROG（？");
        assert_eq!(
            page.html,
            format!(
                "<dl><div><dt class=\"two\">暱稱</dt><dd>baihu、白狐</dd></div>\
                 <div><dt class=\"two\">興趣</dt><dd>玩遊戲、{}</dd></div></dl>\
                 <p>115 HCSH -&gt; <del>真國立大學</del> FJU</p>\
                 <dl><div><dt class=\"two\">座標</dt><dd>新莊</dd></div><div><dt>唯一信仰</dt><dd>ROG（？</dd></div></dl>",
                spoiler("<del>你</del>")
            )
        );
        assert_eq!(page.terms, ["暱稱", "興趣", "座標", "唯一信仰"]);
        let bold = "<dl><div><dt class=\"two\">生日</dt><dd>3/21</dd></div><div><dt>Discord</dt><dd>baihu</dd></div></dl>";
        for source in ["**生日：**3/21\nDiscord: baihu", "**生日**：3/21\n*Discord*: baihu"] {
            assert_eq!(profile(source).html, bold, "{source}");
        }
        assert_eq!(
            profile("嗨\n興趣：\n玩遊戲\n**寫** bot\n座標：新莊").html,
            "<p>嗨</p><dl><div><dt class=\"two\">興趣</dt><dd>玩遊戲<br><strong>寫</strong> bot</dd></div>\
             <div><dt class=\"two\">座標</dt><dd>新莊</dd></div></dl>"
        );
        // One alone is a sentence, and so is what comes before a list, an address or a time.
        for source in [
            "他說：「好。」\n然後就走了",
            "興趣：玩\n\n我喜歡：\n\n- 貓\n- 狗",
            "https://a.tw/x\n12:30 起床\n我最喜歡的三件事情是：吃、睡",
            "",
        ] {
            let page = profile(source);
            assert_eq!((page.html, page.terms.len()), (html(source), 0), "{source}");
        }
    }

    #[test]
    fn plain_text() {
        let text = plain("# 標題\n\n第一段**粗體**，||祕密||。\n還是第一段\n\n- 一\n- 二\n\n```rust\nlet x;\n```\n\n![圖](/uploads/a.png)");
        assert_eq!(text, "標題\n第一段粗體，▒▒▒。\n還是第一段\n一\n二");
    }

    #[test]
    fn excerpts_skip_what_is_not_running_text() {
        let source = "# 標題\n\n先說結論。\n\n| 時間 | 做什麼 |\n|-|-|\n| 高二 | 作品 |\n\n- 一\n\n再說**過程**。";
        assert_eq!(excerpt(source, 50), "先說結論。再說過程。");
        assert_eq!(excerpt("- 只有清單\n- 兩項", 50), "只有清單兩項");
        assert_eq!(excerpt("一二三四五六七八九十", 5), "一二三四五…");
        assert_eq!(excerpt("![圖](/uploads/a.png)", 50), "");
    }

    #[test]
    fn finds_uploads() {
        assert_eq!(uploads("![](/uploads/a-1.webp) [x](/uploads/b.pdf) /uploads/"), ["a-1.webp", "b.pdf"]);
    }

    #[test]
    fn odd_input_does_not_panic() {
        for source in ["", "**", "***", "||", "|a|\n|-|", "`", "```", "[^1]: x", "> [!NOTE]\n> hi", "**：**：**", "\\", "~~~\n**a"] {
            render(source, &Options::default());
            plain(source);
        }
    }

    #[test]
    fn blocks_are_the_same_page_in_pieces() {
        let source = "# 一\n\n第一段\n還是第一段\n\n- a\n- b\n\n```rust\nlet x = 1;\n```\n\n![](a.png)\n![](b.png)\n\n有註腳[^1]\n\n---\n\n<div>\n\n**粗體：**後面\n\n[^1]: 註腳\n";
        let options = Options::default();
        let blocks = blocks(source, &options);
        assert_eq!(blocks.iter().map(|block| block.html.as_str()).collect::<String>(), render(source, &options).html);
        assert_eq!(blocks.iter().map(|block| block.line).collect::<Vec<_>>(), [0, 2, 5, 8, 12, 15, 17, 21, 24]);
        assert!(blocks[4].html.matches("<figure>").count() == 2 && blocks[8].html.starts_with("<section class=\"notes\""));
        assert!(super::blocks("", &options).is_empty());
    }

    #[test]
    fn pictures_can_be_shown_while_they_are_sent() {
        let source = "![](uploading-abc)";
        assert!(render(source, &Options::default()).html.contains("圖片上傳中"));
        let picture = |_: &str| Some(Picture { src: "blob:x".into(), ..Picture::default() });
        assert!(render(source, &Options { site: "", picture: &picture }).html.contains("<img src=\"blob:x\""));
    }
}
