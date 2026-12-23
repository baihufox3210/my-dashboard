//! What the keys and menus of the editor do to a text. Nothing here touches the page.
//! Positions are byte offsets.

use std::ops::Range;

/// Puts `text` in place of `range`. `select` is what is selected afterwards, counted from the
/// start of the new text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub select: Range<usize>,
}

impl Edit {
    fn typed(at: usize, text: String) -> Self {
        let end = text.len();
        Self { range: at..at, text, select: end..end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Text,
    Heading(usize),
    Quote,
    List,
    Numbered,
    Todo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    Code,
    Spoiler,
}

impl Mark {
    fn text(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Strike => "~~",
            Self::Code => "`",
            Self::Spoiler => "||",
        }
    }

    /// Whether a text that borders on this many of the mark's characters has the mark. One star
    /// is italic, two are bold and three are both.
    fn has(self, run: usize) -> bool {
        match self {
            Self::Bold => run >= 2,
            Self::Italic => run % 2 == 1,
            Self::Code => run == 1,
            Self::Strike | Self::Spoiler => run >= 2,
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::Bold => "粗體",
            Self::Italic => "斜體",
            Self::Strike => "刪除線",
            Self::Code => "code",
            Self::Spoiler => "暴雷內容",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Picture,
    Block(Block),
    Code,
    Divider,
    Table,
    Spoiler,
    Link,
    Terminal,
    Project,
    Rows,
    Names,
    GitHub,
}

/// What the `/` menu offers: the name, the Markdown it stands for, and other words that find it.
/// The last ones only mean something in the introduction.
pub const COMMANDS: [(Command, &str, &str, &str); 19] = [
    (Command::Picture, "圖片", "", "image img picture photo tupian 照片"),
    (Command::Block(Block::Text), "內文", "", "text paragraph 文字 段落"),
    (Command::Block(Block::Heading(1)), "大標題", "#", "h1 heading title 標題 1"),
    (Command::Block(Block::Heading(2)), "中標題", "##", "h2 heading 標題 2"),
    (Command::Block(Block::Heading(3)), "小標題", "###", "h3 heading 標題 3"),
    (Command::Block(Block::List), "清單", "-", "list bullet ul 項目 條列"),
    (Command::Block(Block::Numbered), "編號清單", "1.", "numbered ordered ol 數字"),
    (Command::Block(Block::Todo), "待辦清單", "[ ]", "todo task check 勾選"),
    (Command::Block(Block::Quote), "引用", ">", "quote blockquote 引言"),
    (Command::Table, "表格", "|", "table"),
    (Command::Code, "程式碼", "```", "code block 代碼"),
    (Command::Spoiler, "暴雷", "||", "spoiler hide 爆雷 隱藏"),
    (Command::Link, "連結", "[ ]( )", "link url 網址"),
    (Command::Divider, "分隔線", "---", "divider hr line 分割"),
    (Command::Terminal, "終端機", "$", "terminal console shell 指令 命令"),
    (Command::Project, "專案", "###", "project repo 作品"),
    (Command::Rows, "一列資料", "| |", "row data 資料 條目 列表"),
    (Command::Names, "技術", "` `", "tech stack skill tag 名稱 標籤"),
    (Command::GitHub, "GitHub 數據", "github", "github stats 貢獻 星圖"),
];
const FOR_ALL: usize = 14;

/// The commands that a word finds, in the order of the menu.
pub fn matching(word: &str, introduction: bool) -> Vec<usize> {
    let word = word.to_lowercase();
    let found = |(_, name, sign, others): &(Command, &str, &str, &str)| {
        name.contains(&word) || others.split(' ').any(|other| other.starts_with(&word)) || (!sign.is_empty() && *sign == word)
    };
    let own = if introduction { FOR_ALL..COMMANDS.len() } else { 0..0 };
    own.chain(0..FOR_ALL).filter(|index| word.is_empty() || found(&COMMANDS[*index])).collect()
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |end| end + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |length| at + length)
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The part at the start of a line that makes it a heading, list item or quote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lead {
    block: Block,
    /// How long it is, without the indentation in front of it.
    length: usize,
    number: usize,
}

fn lead(line: &str) -> Option<Lead> {
    let line = &line[indent(line)..];
    let found = |block, length| Some(Lead { block, length, number: 0 });
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        return found(Block::Heading(hashes), hashes + 1);
    }
    if line.starts_with('>') {
        return found(Block::Quote, 1 + usize::from(line.starts_with("> ")));
    }
    if ["- [ ] ", "- [x] ", "- [X] "].iter().any(|start| line.starts_with(start)) {
        return found(Block::Todo, 6);
    }
    if ["- ", "* ", "+ "].iter().any(|start| line.starts_with(start)) {
        return found(Block::List, 2);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) && line[digits..].starts_with(". ") {
        return Some(Lead { block: Block::Numbered, length: digits + 2, number: line[..digits].parse().unwrap_or(1) });
    }
    None
}

fn written(block: Block, number: usize) -> String {
    match block {
        Block::Text => String::new(),
        Block::Heading(level) => format!("{} ", "#".repeat(level)),
        Block::Quote => "> ".into(),
        Block::List => "- ".into(),
        Block::Numbered => format!("{number}. "),
        Block::Todo => "- [ ] ".into(),
    }
}

/// What the line at a position is.
pub fn block_at(text: &str, at: usize) -> Block {
    lead(&text[line_start(text, at)..line_end(text, at)]).map_or(Block::Text, |lead| lead.block)
}

/// Makes the selected lines something else. Choosing what they already are turns them back into
/// plain text. The same words stay selected.
pub fn set_block(text: &str, selected: Range<usize>, block: Block) -> Edit {
    let start = line_start(text, selected.start);
    // A selection that ends at the start of a line does not mean that line.
    let last = if selected.end > selected.start { selected.end - usize::from(text[..selected.end].ends_with('\n')) } else { selected.end };
    let end = line_end(text, last.max(start));
    let lines: Vec<&str> = text[start..end].split('\n').collect();
    let mut kinds =
        lines.iter().filter(|line| !line.trim().is_empty()).map(|line| lead(line).map_or(Block::Text, |lead| lead.block)).peekable();
    let same = kinds.peek().is_some() && kinds.all(|kind| kind == block);
    let block = if same { Block::Text } else { block };
    let (mut out, mut from, mut to, mut old, mut number) = (String::new(), None, 0, start, 0);
    for line in &lines {
        let inner = indent(line);
        let gone = inner + lead(line).map_or(0, |lead| lead.length);
        number += 1;
        let new = if line.trim().is_empty() && lines.len() > 1 { String::new() } else { written(block, number) };
        let keep = if matches!(block, Block::Heading(_) | Block::Quote | Block::Text) { "" } else { &line[..inner] };
        let shift = |at: usize| out.len() + keep.len() + new.len() + at.saturating_sub(old + gone);
        if from.is_none() && selected.start <= old + line.len() {
            from = Some(shift(selected.start));
        }
        if selected.end >= old {
            to = shift(selected.end.min(old + line.len()));
        }
        out.push_str(keep);
        out.push_str(&new);
        out.push_str(&line[gone..]);
        out.push('\n');
        old += line.len() + 1;
    }
    out.pop();
    let from = from.unwrap_or(0);
    Edit { range: start..end, select: from..to.max(from), text: out }
}

/// Characters of a mark directly before and after a place.
fn run_around(text: &str, inside: &Range<usize>, mark: Mark) -> usize {
    let c = mark.text().as_bytes()[0];
    let before = text.as_bytes()[..inside.start].iter().rev().take_while(|byte| **byte == c).count();
    let after = text.as_bytes()[inside.end..].iter().take_while(|byte| **byte == c).count();
    before.min(after)
}

fn run_within(text: &str, inside: &Range<usize>, mark: Mark) -> usize {
    let c = mark.text().as_bytes()[0];
    let part = &text.as_bytes()[inside.clone()];
    let before = part.iter().take_while(|byte| **byte == c).count();
    let after = part.iter().rev().take_while(|byte| **byte == c).count();
    if before == part.len() { 0 } else { before.min(after) }
}

/// The selection without the white space around it, because Markdown needs the marks to touch
/// the words.
fn trimmed(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + part.len() - part.trim_start().len();
    start..(start + part.trim().len())
}

/// The parts of a selection that each get their own marks. Marks cannot reach over the start of
/// a list item or over an empty line.
fn pieces(text: &str, selected: Range<usize>, mark: Mark) -> Vec<Range<usize>> {
    let part = &text[selected.clone()];
    let first = line_start(text, selected.start);
    let plain = mark == Mark::Spoiler && !text[first..selected.end].split('\n').any(|line| lead(line).is_some());
    let mut pieces: Vec<Range<usize>> = Vec::new();
    let mut at = selected.start;
    let mut joined = false;
    for line in part.split('\n') {
        let skip = if at == line_start(text, at) { indent(line) + lead(line).map_or(0, |lead| lead.length) } else { 0 };
        let piece = trimmed(text, at + skip.min(line.len())..at + line.len());
        if piece.is_empty() {
            joined = false;
        } else if let Some(last) = pieces.last_mut().filter(|_| joined && plain) {
            last.end = piece.end;
        } else {
            pieces.push(piece);
            joined = true;
        }
        at += line.len() + 1;
    }
    pieces
}

/// Whether the selected words have a mark.
pub fn marked(text: &str, selected: Range<usize>, mark: Mark) -> bool {
    let pieces = pieces(text, selected, mark);
    !pieces.is_empty() && pieces.iter().all(|piece| mark.has(run_around(text, piece, mark)) || mark.has(run_within(text, piece, mark)))
}

/// Adds a mark to the selected words, or takes it off when they have it.
pub fn toggle(text: &str, selected: Range<usize>, mark: Mark) -> Edit {
    let sign = mark.text();
    let pieces = pieces(text, selected.clone(), mark);
    if pieces.is_empty() {
        let words = mark.placeholder();
        let at = selected.start;
        return Edit { range: at..at, text: format!("{sign}{words}{sign}"), select: sign.len()..sign.len() + words.len() };
    }
    let off = marked(text, selected, mark);
    let outside = |piece: &Range<usize>| off && mark.has(run_around(text, piece, mark));
    let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
    let start = if outside(first) { first.start - sign.len() } else { first.start };
    let end = if outside(last) { last.end + sign.len() } else { last.end };
    let (mut out, mut at) = (String::new(), start);
    let mut select = None;
    let mut select_end = 0;
    for piece in &pieces {
        let words = if !off {
            out.push_str(&text[at..piece.start]);
            out.push_str(sign);
            at = piece.end;
            &text[piece.clone()]
        } else if outside(piece) {
            out.push_str(&text[at..piece.start - sign.len()]);
            at = piece.end + sign.len();
            &text[piece.clone()]
        } else {
            out.push_str(&text[at..piece.start]);
            at = piece.end;
            &text[piece.start + sign.len()..piece.end - sign.len()]
        };
        select.get_or_insert(out.len());
        out.push_str(words);
        select_end = out.len();
        if !off {
            out.push_str(sign);
        }
    }
    Edit { range: start..end, text: out, select: select.unwrap_or(0)..select_end }
}

fn is_address(text: &str) -> bool {
    (text.starts_with("https://") || text.starts_with("http://")) && !text.contains(char::is_whitespace)
}

/// Makes a link of the selected words. An address that is selected becomes the target.
pub fn link(text: &str, selected: Range<usize>, target: Option<&str>) -> Edit {
    let selected = if text[selected.clone()].contains('\n') { selected.start..selected.start } else { trimmed(text, selected) };
    let part = &text[selected.clone()];
    if is_address(part) && target.is_none() {
        return Edit { text: format!("[文字]({part})"), select: 1..1 + "文字".len(), range: selected };
    }
    let words = if part.is_empty() { "文字" } else { part };
    let target = target.unwrap_or("https://");
    let start = words.len() + 3;
    Edit { text: format!("[{words}]({target})"), select: start..start + target.len(), range: selected }
}

/// Pasting an address over some words turns them into a link.
pub fn paste_over(text: &str, selected: Range<usize>, pasted: &str) -> Option<Edit> {
    let words = text[selected.clone()].trim();
    let pasted = pasted.trim();
    let fits = !words.is_empty() && !words.contains(['\n', '[', ']']) && !is_address(words) && is_address(pasted);
    fits.then(|| {
        let edit = link(text, selected, Some(pasted));
        Edit { select: edit.text.len()..edit.text.len(), ..edit }
    })
}

/// Does what a command of the `/` menu says. Pictures need a file first, so they are not here.
pub fn run(text: &str, selected: Range<usize>, command: Command) -> Edit {
    let on_own_line = if selected.start == line_start(text, selected.start) { "" } else { "\n" };
    let n = on_own_line.len();
    match command {
        Command::Block(block) => set_block(text, selected, block),
        Command::Spoiler => toggle(text, selected, Mark::Spoiler),
        Command::Link => link(text, selected, None),
        Command::Code => {
            let code = &text[selected.clone()];
            Edit { text: format!("{on_own_line}```\n{code}\n```\n"), select: n + 4..n + 4 + code.len(), range: selected }
        }
        Command::Divider => {
            let text = format!("{on_own_line}\n---\n\n");
            Edit { select: text.len()..text.len(), text, range: selected }
        }
        Command::Table => {
            Edit { text: format!("{on_own_line}| 欄位 | 內容 |\n| --- | --- |\n|  |  |\n"), select: n + 2..n + 8, range: selected }
        }
        Command::Picture => Edit { text: String::new(), select: 0..0, range: selected },
        Command::Terminal => example(on_own_line, "```console\n$ ⟦whoami⟧\n\n$\n```\n", selected),
        Command::Project => example(on_own_line, "### [⟦名稱⟧](https://github.com/)\n\n介紹\n\n`Rust` `SQLite`\n", selected),
        Command::Rows => example(on_own_line, "| ⟦名稱⟧ | 內容 |\n", selected),
        Command::Names => example(on_own_line, "`⟦Rust⟧` `SQLite`\n", selected),
        Command::GitHub => example(on_own_line, "```github\n⟦帳號⟧\n```\n", selected),
    }
}

/// Something to write over, which is between the brackets.
fn example(before: &str, text: &str, range: Range<usize>) -> Edit {
    let text = format!("{before}{text}");
    let from = text.find('⟦').unwrap_or_default();
    let text = text.replacen('⟦', "", 1);
    let to = text.find('⟧').unwrap_or(from);
    Edit { range, text: text.replacen('⟧', "", 1), select: from..to }
}

/// The word behind a `/` at the caret, when it asks for the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slash {
    /// Where the `/` is.
    pub at: usize,
    pub word: String,
}

pub fn slash(text: &str, caret: usize) -> Option<Slash> {
    let start = line_start(text, caret);
    let line = &text[start..caret];
    let (at, sign) = line.char_indices().rev().find(|(_, c)| matches!(c, '/' | '／') || c.is_whitespace())?;
    if sign.is_whitespace() || line[..at].chars().next_back().is_some_and(|before| !before.is_whitespace()) {
        return None;
    }
    let word = &line[at + sign.len_utf8()..];
    (word.chars().count() <= 14 && !in_code(text, start)).then(|| Slash { at: start + at, word: word.to_owned() })
}

/// Whether a line is part of a code block.
pub fn in_code(text: &str, line_start: usize) -> bool {
    text[..line_start].lines().filter(|line| line.trim_start().starts_with("```")).count() % 2 == 1
}

/// Takes the `/word` out and runs the command there, in one step that can be undone at once.
pub fn choose(text: &str, slash: &Slash, caret: usize, command: Command) -> Edit {
    let at = slash.at;
    let rest = format!("{}{}", &text[..at], &text[caret..]);
    let edit = run(&rest, at..at, command);
    let (start, end) = (edit.range.start.min(at), edit.range.end.max(at));
    let before = &rest[start..edit.range.start];
    let new = format!("{before}{}{}", edit.text, &rest[edit.range.end..end]);
    let select = edit.select.start + before.len()..edit.select.end + before.len();
    Edit { range: start..end + (caret - at), text: new, select }
}

/// The cells of a table row, without the bars and the spaces next to them.
fn cells(text: &str, start: usize, end: usize) -> Vec<Range<usize>> {
    let line = &text[start..end];
    let mut bars: Vec<usize> = Vec::new();
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        if c == '|' && !escaped {
            bars.push(at);
        }
        escaped = c == '\\' && !escaped;
    }
    bars.windows(2)
        .map(|pair| {
            let cell = start + pair[0] + 1..start + pair[1];
            let inner = trimmed(text, cell.clone());
            if inner.is_empty() { (cell.start + 1).min(cell.end)..(cell.start + 1).min(cell.end) } else { inner }
        })
        .collect()
}

fn is_row(line: &str) -> bool {
    let line = line.trim();
    line.len() > 1 && line.starts_with('|') && line.ends_with('|')
}

fn is_ruler(line: &str) -> bool {
    is_row(line) && line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn empty_row(cells: usize) -> String {
    format!("|{}", "  |".repeat(cells))
}

/// Leaves a list, a quote or a table. Text right below would still be part of it, so an empty
/// line stays in between.
fn leave(text: &str, start: usize, end: usize) -> Edit {
    let apart = if start == 0 || text[..start].ends_with("\n\n") { "" } else { "\n" };
    Edit { range: start..end, text: apart.to_owned(), select: apart.len()..apart.len() }
}

/// Enter at the end of a list item, quote or table row starts the next one; on an empty one it
/// ends the list. The first row becomes the heading of a table, unless rows need none.
pub fn enter(text: &str, caret: usize, headless: bool) -> Option<Edit> {
    let (start, end) = (line_start(text, caret), line_end(text, caret));
    if in_code(text, start) {
        return None;
    }
    let (line, before) = (&text[start..end], &text[start..caret]);
    if is_row(line) && caret == end {
        let cells = cells(text, start, end);
        let above = if start == 0 { "" } else { &text[line_start(text, start - 1)..start - 1] };
        if cells.iter().all(|cell| text[cell.clone()].trim().is_empty()) && is_row(above) {
            return Some(leave(text, start, end));
        }
        let ruler =
            if headless || is_row(above) || is_ruler(line) { String::new() } else { format!("\n|{}", " --- |".repeat(cells.len())) };
        let new = format!("{ruler}\n{}", empty_row(cells.len()));
        let at = ruler.len() + 3;
        return Some(Edit { range: caret..caret, text: new, select: at..at });
    }
    let lead = lead(line).filter(|lead| !matches!(lead.block, Block::Heading(_)))?;
    let inner = indent(line);
    if before.len() < inner + lead.length {
        return None;
    }
    if line[inner + lead.length..].trim().is_empty() {
        // Out of an inner list first.
        return if inner > 0 { tab(text, caret..caret, true) } else { Some(leave(text, start, end)) };
    }
    Some(Edit::typed(caret, format!("\n{}{}", &line[..inner], written(lead.block, lead.number + 1))))
}

/// Tab goes to the next cell of a table, adding a row after the last one, and moves list items
/// to the right; with Shift it goes the other way. Elsewhere Tab leaves the field as usual.
pub fn tab(text: &str, selected: Range<usize>, back: bool) -> Option<Edit> {
    let (start, end) = (line_start(text, selected.start), line_end(text, selected.start));
    let line = &text[start..end];
    if in_code(text, start) {
        return None;
    }
    if is_row(line) {
        return step(text, selected.start, start, end, back);
    }
    lead(line).filter(|lead| !matches!(lead.block, Block::Heading(_) | Block::Quote))?;
    let last = line_end(text, selected.end.max(start));
    let (mut out, mut from, mut to, mut old) = (String::new(), selected.start, selected.end, start);
    for line in text[start..last].split('\n') {
        let (gone, added) = if back { (indent(line).min(3), "") } else { (0, "   ") };
        let new = &line[gone..];
        let moved =
            |at: usize, new_at: usize| if at > old || (at == old && !back) { new_at + added.len() - gone.min(at - old) } else { new_at };
        (from, to) = (
            if selected.start >= old { moved(selected.start, from) } else { from },
            if selected.end >= old { moved(selected.end, to) } else { to },
        );
        out.push_str(added);
        out.push_str(new);
        out.push('\n');
        old += line.len() + 1;
    }
    out.pop();
    Some(Edit { range: start..last, text: out, select: from.max(start) - start..to.max(start) - start })
}

fn step(text: &str, caret: usize, start: usize, end: usize, back: bool) -> Option<Edit> {
    let select = |cell: &Range<usize>| Some(Edit { range: cell.clone(), text: text[cell.clone()].to_owned(), select: 0..cell.len() });
    let here = cells(text, start, end);
    let index = here.iter().position(|cell| caret <= cell.end).unwrap_or(here.len().saturating_sub(1));
    if back {
        if let Some(cell) = index.checked_sub(1).and_then(|index| here.get(index)) {
            return select(cell);
        }
        let mut line = start;
        while line > 0 {
            let above = line_start(text, line - 1);
            let row = &text[above..line - 1];
            if !is_row(row) {
                return None;
            }
            if !is_ruler(row) {
                return cells(text, above, line - 1).last().and_then(select);
            }
            line = above;
        }
        return None;
    }
    if let Some(cell) = here.get(index + 1) {
        return select(cell);
    }
    let mut at = end;
    while at < text.len() {
        let below = line_end(text, at + 1);
        let row = &text[at + 1..below];
        if !is_row(row) {
            break;
        }
        if !is_ruler(row) {
            return cells(text, at + 1, below).first().and_then(select);
        }
        at = below;
    }
    let new = format!("\n{}", empty_row(here.len()));
    Some(Edit { range: at..at, text: new, select: 3..3 })
}

/// Room for pictures at the caret, each on a line of its own. A name marks each of them until
/// its address is known.
pub fn pictures(text: &str, selected: Range<usize>, names: &[String]) -> Edit {
    let (before, after) = (&text[..selected.start], &text[selected.end..]);
    let lead = match before {
        "" => "",
        _ if before.ends_with("\n\n") => "",
        _ if before.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    let tail = match after {
        _ if after.starts_with("\n\n") => "",
        _ if after.starts_with('\n') => "\n",
        _ => "\n\n",
    };
    let list = names.iter().map(|name| format!("![]({name})")).collect::<Vec<_>>().join("\n\n");
    let text = format!("{lead}{list}{tail}");
    Edit { select: text.len()..text.len(), text, range: selected }
}

/// Puts the address in the place of the name, or takes the picture out again.
pub fn settle(text: &str, name: &str, address: Option<&str>) -> Option<Edit> {
    let target = format!("]({name})");
    let at = text.find(&target)?;
    let end = at + target.len();
    if let Some(address) = address {
        return Some(Edit { range: at + 2..end - 1, text: address.to_owned(), select: 0..0 });
    }
    let start = text[..at].rfind("![")?;
    let end = end + text[end..].bytes().take(2).take_while(|byte| *byte == b'\n').count();
    Some(Edit { range: start..end, text: String::new(), select: 0..0 })
}

/// Where a position ends up when a text around it is exchanged.
pub fn shifted(at: usize, edit: &Edit) -> usize {
    if at <= edit.range.start {
        at
    } else if at >= edit.range.end {
        at + edit.text.len() - edit.range.len()
    } else {
        edit.range.start + edit.text.len()
    }
}

/// What a line is part of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Around {
    #[default]
    Text,
    Code,
    /// Nobody will see this on the page.
    Comment,
}

impl Around {
    /// What the next line is part of.
    pub fn after(self, line: &str) -> Self {
        match self {
            Self::Comment if !line.contains("-->") => Self::Comment,
            Self::Comment => Self::Text,
            _ if line.trim_start().starts_with("```") => {
                if self == Self::Code {
                    Self::Text
                } else {
                    Self::Code
                }
            }
            Self::Text if line.rfind("<!--").is_some_and(|start| !line[start..].contains("-->")) => Self::Comment,
            _ => self,
        }
    }
}

/// The signs of Markdown in a line, which are drawn softer than the words.
pub fn signs(line: &str, around: Around) -> Vec<Range<usize>> {
    if around == Around::Comment {
        return std::iter::once(0..line.len()).filter(|all| !all.is_empty()).collect();
    }
    let fence = line.trim_start().starts_with("```");
    if around == Around::Code && !fence {
        return Vec::new();
    }
    let ruler = line.trim().len() > 2 && ["-", "*", "_"].iter().any(|sign| line.trim().trim_matches(|c| sign.contains(c)).is_empty());
    let mut signs: Vec<Range<usize>> = Vec::new();
    if fence || ruler || is_ruler(line) {
        signs.push(0..line.len());
        return signs;
    }
    let mut add = |range: Range<usize>| match signs.last_mut() {
        Some(last) if last.end == range.start => last.end = range.end,
        _ if range.is_empty() => {}
        _ => signs.push(range),
    };
    let mut at = indent(line) + lead(line).map_or(0, |lead| lead.length);
    add(indent(line)..at);
    let row = is_row(line);
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at..];
        let same = rest.len() - rest.trim_start_matches(c).len();
        let length = match c {
            '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            '`' => match rest[same..].find(&rest[..same]) {
                Some(end) => {
                    add(at..at + same);
                    add(at + same + end..at + 2 * same + end);
                    2 * same + end
                }
                None => same,
            },
            '*' => {
                add(at..at + same);
                same
            }
            '<' if tag(rest).is_some() => {
                let length = tag(rest).unwrap_or(1);
                add(at..at + length);
                length
            }
            '~' | '|' if same >= 2 || (c == '|' && row) => {
                add(at..at + same);
                same
            }
            '[' => {
                add(at..at + 1);
                1
            }
            '!' if rest.starts_with("![") => {
                add(at..at + 2);
                2
            }
            ']' if rest.starts_with("](") => {
                let end = rest.find(')').map_or(rest.len(), |end| end + 1);
                add(at..at + end);
                end
            }
            ']' => {
                add(at..at + 1);
                1
            }
            _ => c.len_utf8(),
        };
        at += length;
    }
    signs
}

/// How long the HTML at the start of a text is.
fn tag(text: &str) -> Option<usize> {
    if text.starts_with("<!--") {
        return Some(text.find("-->").map_or(text.len(), |end| end + 3));
    }
    let name = text[1..].trim_start_matches('/');
    let after = name.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    let named = name.starts_with(|c: char| c.is_ascii_alphabetic()) && after.starts_with(['>', '/', ' ']);
    named.then(|| text.find('>')).flatten().map(|end| end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text with `[` and `]` around the selection, or `|` at the caret, written as ⟦ ⟧ and ‸.
    fn read(shown: &str) -> (String, Range<usize>) {
        if let Some(at) = shown.find('‸') {
            return (shown.replace('‸', ""), at..at);
        }
        let (start, end) = (shown.find('⟦').unwrap(), shown.find('⟧').unwrap());
        (shown.replace(['⟦', '⟧'], ""), start..end - '⟦'.len_utf8())
    }

    fn show(text: &str, edit: &Edit) -> String {
        let mut out = text.to_owned();
        out.replace_range(edit.range.clone(), &edit.text);
        let (from, to) = (edit.range.start + edit.select.start, edit.range.start + edit.select.end);
        if from == to {
            out.insert(from, '‸');
        } else {
            out.insert(to, '⟧');
            out.insert(from, '⟦');
        }
        out
    }

    #[track_caller]
    fn check(before: &str, work: impl Fn(&str, Range<usize>) -> Edit, after: &str) {
        let (text, selected) = read(before);
        assert_eq!(show(&text, &work(&text, selected)), after);
    }

    #[test]
    fn lines_change_what_they_are() {
        let block = |block| move |text: &str, selected| set_block(text, selected, block);
        check("一\n⟦二⟧三\n四", block(Block::Heading(2)), "一\n## ⟦二⟧三\n四");
        check("## 二‸", block(Block::Heading(3)), "### 二‸");
        check("## ⟦二⟧", block(Block::Heading(2)), "⟦二⟧");
        check("⟦a\nb⟧", block(Block::Numbered), "1. ⟦a\n2. b⟧");
        check("⟦a\n\nb\n⟧c", block(Block::List), "- ⟦a\n\n- b⟧\nc");
        check("- [x] 做‸完", block(Block::Text), "做‸完");
        check("  - 內‸層", block(Block::Numbered), "  1. 內‸層");
        check("‸", block(Block::Quote), "> ‸");
    }

    #[test]
    fn marks_go_on_and_off() {
        let mark = |mark| move |text: &str, selected| toggle(text, selected, mark);
        check("這是⟦重點 ⟧。", mark(Mark::Bold), "這是**⟦重點⟧** 。");
        check("這是**⟦重點⟧**。", mark(Mark::Bold), "這是⟦重點⟧。");
        check("這是⟦**重點**⟧。", mark(Mark::Bold), "這是⟦重點⟧。");
        check("**⟦重點⟧**", mark(Mark::Italic), "***⟦重點⟧***");
        check("***⟦重點⟧***", mark(Mark::Italic), "**⟦重點⟧**");
        check("***⟦重點⟧***", mark(Mark::Bold), "*⟦重點⟧*");
        check("⟦- a\n- b⟧", mark(Mark::Bold), "- **⟦a**\n- **b⟧**");
        check("- ⟦**a**\n- **b**⟧", mark(Mark::Bold), "- ⟦a\n- b⟧");
        check("⟦一\n二\n\n三⟧", mark(Mark::Spoiler), "||⟦一\n二||\n\n||三⟧||");
        check("寫‸", mark(Mark::Strike), "寫~~⟦刪除線⟧~~");
        let (text, selected) = read("**⟦a⟧**");
        assert!(marked(&text, selected.clone(), Mark::Bold) && !marked(&text, selected, Mark::Italic));
    }

    #[test]
    fn links() {
        check("看⟦這裡⟧", |text, selected| link(text, selected, None), "看[這裡](⟦https://⟧)");
        check("⟦https://a.tw⟧", |text, selected| link(text, selected, None), "[⟦文字⟧](https://a.tw)");
        let (text, selected) = read("看⟦這裡⟧。");
        assert_eq!(show(&text, &paste_over(&text, selected.clone(), " https://a.tw/x ").unwrap()), "看[這裡](https://a.tw/x)‸。");
        assert!(paste_over(&text, selected, "不是網址").is_none() && paste_over(&text, 0..0, "https://a.tw").is_none());
    }

    #[test]
    fn the_menu() {
        assert_eq!(slash("寫 /圖", 8), Some(Slash { at: 4, word: "圖".into() }));
        assert_eq!(slash("／", 3), Some(Slash { at: 0, word: String::new() }));
        for text in ["https://", "a/b", "/圖 片", "1/2", "字/", "```\n/"] {
            assert_eq!(slash(text, text.len()), None, "{text}");
        }
        assert_eq!((matching("", false).len(), matching("", true).len()), (FOR_ALL, COMMANDS.len()));
        let names = |word: &str| matching(word, false).into_iter().map(|index| COMMANDS[index].1).collect::<Vec<_>>();
        assert_eq!(names("h2"), ["中標題"]);
        assert_eq!(names("標題"), ["大標題", "中標題", "小標題"]);
        assert_eq!(names("圖"), ["圖片"]);
        assert_eq!(names("##"), ["中標題"]);
        assert!(names("沒有").is_empty() && names("終端機").is_empty());
        assert_eq!(matching("###", true).into_iter().map(|index| COMMANDS[index].1).collect::<Vec<_>>(), ["專案", "小標題"]);
    }

    #[test]
    fn commands_replace_what_was_typed() {
        let run = |before: &str, command: Command| {
            let (text, caret) = read(before);
            let slash = slash(&text, caret.start).unwrap();
            show(&text, &choose(&text, &slash, caret.start, command))
        };
        assert_eq!(run("a\n/h2‸", Command::Block(Block::Heading(2))), "a\n## ‸");
        assert_eq!(run("已經寫了 /h2‸ 後面", Command::Block(Block::Heading(2))), "## 已經寫了 ‸ 後面");
        assert_eq!(run("/‸\n後", Command::Code), "```\n‸\n```\n\n後");
        assert_eq!(run("前 /表‸", Command::Table), "前 \n| ⟦欄位⟧ | 內容 |\n| --- | --- |\n|  |  |\n");
        assert_eq!(run("/‸", Command::Spoiler), "||⟦暴雷內容⟧||");
        assert_eq!(run("/‸", Command::Divider), "\n---\n\n‸");
        assert_eq!(run("a /圖‸b", Command::Picture), "a ‸b");
        assert_eq!(run("/‸", Command::Terminal), "```console\n$ ⟦whoami⟧\n\n$\n```\n");
        assert_eq!(run("a /‸", Command::GitHub), "a \n```github\n⟦帳號⟧\n```\n");
        assert_eq!(run("/‸", Command::Rows), "| ⟦名稱⟧ | 內容 |\n");
    }

    #[test]
    fn enter_goes_on_with_lists_and_tables() {
        let press = |before: &str| {
            let (text, caret) = read(before);
            enter(&text, caret.start, false).map(|edit| show(&text, &edit))
        };
        assert_eq!(press("- a‸").as_deref(), Some("- a\n- ‸"));
        assert_eq!(press("  9. a‸b").as_deref(), Some("  9. a\n  10. ‸b"));
        assert_eq!(press("- [x] a‸").as_deref(), Some("- [x] a\n- [ ] ‸"));
        assert_eq!(press("- a\n- ‸").as_deref(), Some("- a\n\n‸"));
        assert_eq!(press("- a\n  - b\n  - ‸").as_deref(), Some("- a\n  - b\n- ‸"));
        assert_eq!(press("> a\n> ‸\n\nb").as_deref(), Some("> a\n\n‸\n\nb"));
        assert_eq!(press("> a‸").as_deref(), Some("> a\n> ‸"));
        assert_eq!(press("| a | b |‸").as_deref(), Some("| a | b |\n| --- | --- |\n| ‸ |  |"));
        assert_eq!(press("| a |\n| --- |‸").as_deref(), Some("| a |\n| --- |\n| ‸ |"));
        assert_eq!(press("| a |\n| --- |\n| b |‸").as_deref(), Some("| a |\n| --- |\n| b |\n| ‸ |"));
        assert_eq!(press("| a |\n| --- |\n|  |‸").as_deref(), Some("| a |\n| --- |\n\n‸"));
        for text in ["‸- a", "文字‸", "# 標題‸", "```\n- a‸"] {
            assert_eq!(press(text), None, "{text}");
        }
        let (text, caret) = read("| a | b |‸");
        assert_eq!(enter(&text, caret.start, true).map(|edit| show(&text, &edit)).as_deref(), Some("| a | b |\n| ‸ |  |"));
    }

    #[test]
    fn tab_moves_through_tables_and_lists() {
        let press = |before: &str, back: bool| {
            let (text, selected) = read(before);
            tab(&text, selected, back).map(|edit| show(&text, &edit))
        };
        assert_eq!(press("| a‸ | b |", false).as_deref(), Some("| a | ⟦b⟧ |"));
        assert_eq!(press("| a | b‸ |\n| --- | --- |\n| c |  |", false).as_deref(), Some("| a | b |\n| --- | --- |\n| ⟦c⟧ |  |"));
        assert_eq!(press("| c | d‸ |\n後面", false).as_deref(), Some("| c | d |\n| ‸ |  |\n後面"));
        assert_eq!(press("| a | b |\n| --- | --- |\n| c‸ | d |", true).as_deref(), Some("| a | ⟦b⟧ |\n| --- | --- |\n| c | d |"));
        assert_eq!(press("- a\n- b‸", false).as_deref(), Some("- a\n   - b‸"));
        assert_eq!(press("- a\n   - b‸", true).as_deref(), Some("- a\n- b‸"));
        assert_eq!(press("⟦- a\n- b⟧", false).as_deref(), Some("   ⟦- a\n   - b⟧"));
        assert_eq!(press("文字‸", false), None);
    }

    #[test]
    fn pictures_find_their_place() {
        let two = ["uploading-a".to_owned(), "uploading-b".to_owned()];
        check("前‸後", |text, at| pictures(text, at, &two[..1]), "前\n\n![](uploading-a)\n\n‸後");
        check("前\n‸\n後", |text, at| pictures(text, at, &two), "前\n\n![](uploading-a)\n\n![](uploading-b)\n‸\n後");
        let text = "前\n\n![](uploading-a)\n\n後";
        let edit = settle(text, "uploading-a", Some("/uploads/x.webp")).unwrap();
        assert_eq!(show(text, &edit).replace('‸', ""), "前\n\n![](/uploads/x.webp)\n\n後");
        assert_eq!((shifted(2, &edit), shifted(text.len(), &edit)), (2, text.len() + 4));
        assert_eq!(show(text, &settle(text, "uploading-a", None).unwrap()).replace('‸', ""), "前\n\n後");
        assert!(settle(text, "uploading-z", None).is_none());
    }

    #[test]
    fn signs_are_softer_than_words() {
        let soft = |line: &str, code: bool| {
            signs(line, if code { Around::Code } else { Around::Text })
                .into_iter()
                .map(|range| line[range].to_owned())
                .collect::<Vec<_>>()
                .join("·")
        };
        assert_eq!(soft("## 標題", false), "## ");
        assert_eq!(soft("- [x] **粗**和`a*b`", false), "- [x] **·**·`·`");
        assert_eq!(soft("![圖](/uploads/a.webp)後 [連](https://a)", false), "![·](/uploads/a.webp)·[·](https://a)");
        assert_eq!(soft("| a | b |", false), "|·|·|");
        assert_eq!(soft("| --- | :-: |", false), "| --- | :-: |");
        assert_eq!(soft("a | b ||雷|| \\*", false), "||·||");
        assert_eq!(soft("let x = **p;", true), "");
        assert_eq!(soft("```rust", false), "```rust");
        assert_eq!(soft("---", false), "---");
        assert_eq!(soft("<p align=\"center\">中</p> 1 < 2 <https://a.tw>", false), "<p align=\"center\">·</p>");
        assert_eq!(soft("前 <!-- 註", false), "<!-- 註");
        let mut around = Around::default();
        let mut seen = Vec::new();
        for line in ["字 <!-- 註", "", "```", "--> 字", "字 <!-- 註 -->", "```", "<!--", "```", "字"] {
            seen.push(around);
            around = around.after(line);
        }
        let (text, code, comment) = (Around::Text, Around::Code, Around::Comment);
        assert_eq!(seen, [text, comment, comment, comment, text, text, code, code, text]);
        assert!(signs("# 註", comment).iter().eq([&(0.."# 註".len())]) && signs("", comment).is_empty());
    }
}
