//! Word counts and shortening that treat Chinese properly.

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30ff | 0x31f0..=0x31ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff
        | 0xac00..=0xd7af | 0x1100..=0x11ff | 0x3005..=0x3007 | 0x20000..=0x323af)
}

/// Full-width punctuation, which has no space around it in Chinese text.
pub fn is_cjk_punctuation(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{3004}' | '\u{3008}'..='\u{3020}' | '\u{3030}' | '！'..='／' | '：'..='＠' | '［'..='｀' | '｛'..='･' | '—' | '…' | '‘'..='‟' | '·')
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub words: usize,
    pub minutes: usize,
}

/// Every CJK character is a word; other scripts count whole words.
pub fn stats(text: &str) -> Stats {
    let (mut cjk, mut other, mut inside) = (0usize, 0usize, false);
    for c in text.chars() {
        if is_cjk(c) {
            cjk += 1;
            inside = false;
        } else if c.is_alphanumeric() {
            other += usize::from(!inside);
            inside = true;
        } else if !matches!(c, '\'' | '’' | '-') {
            inside = false;
        }
    }
    let minutes = (cjk as f64 / 400.0 + other as f64 / 220.0).round() as usize;
    Stats { words: cjk + other, minutes: minutes.max(1) }
}

/// Collapses white space, dropping it between two CJK characters where a line break left it.
pub fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        if gap {
            let wide = |c: char| is_cjk(c) || is_cjk_punctuation(c);
            if out.chars().next_back().is_some_and(|last| !(wide(last) && wide(c))) {
                out.push(' ');
            }
            gap = false;
        }
        out.push(c);
    }
    out
}

/// Cuts at `limit` characters, preferring the end of a sentence in the last third.
pub fn shorten(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_owned();
    }
    let cut = &chars[..limit];
    let end = cut.iter().rposition(|c| matches!(c, '。' | '！' | '？' | '!' | '?')).filter(|at| *at >= limit * 2 / 3);
    match end {
        Some(at) => cut[..=at].iter().collect(),
        None => format!(
            "{}…",
            cut.iter().collect::<String>().trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '，' | '、' | ',' | '；'))
        ),
    }
}

/// The lines of a text in large letters. They end where it pauses, and take in the next part as
/// long as that makes them no longer than the longest part.
pub fn verses(text: &str) -> Vec<&str> {
    let pause = |c: char| matches!(c, '，' | '。' | '！' | '？' | '；' | '：');
    let closes = |c: char| pause(c) || matches!(c, '」' | '』' | '）' | '》' | '〉' | '】' | '”' | '’' | '…' | '～');
    let mut ends = Vec::new();
    let mut paused = false;
    for (at, c) in text.char_indices() {
        if paused && !closes(c) {
            ends.push(at);
            paused = false;
        }
        paused |= pause(c);
    }
    ends.push(text.len());
    let long = |from: usize, to: usize| text[from..to].chars().count();
    let starts = [0].into_iter().chain(ends.iter().copied());
    let longest = starts.zip(&ends).map(|(from, to)| long(from, *to)).max().unwrap_or_default();
    let (mut verses, mut from) = (Vec::new(), 0);
    for (index, end) in ends.iter().enumerate() {
        if ends.get(index + 1).is_none_or(|next| long(from, *next) > longest) {
            verses.push(&text[from..*end]);
            from = *end;
        }
    }
    verses
}

/// `1234567` becomes `1,234,567`.
pub fn thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// Minutes and seconds of a song.
pub fn clock(seconds: f64) -> String {
    let seconds = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    escape_into(&mut out, text);
    out
}

pub fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(stats("你好 world, it's 2026"), Stats { words: 5, minutes: 1 });
        assert_eq!(stats(&"字".repeat(1200)).minutes, 3);
        assert_eq!(stats("").words, 0);
    }

    #[test]
    fn squeezes_white_space() {
        assert_eq!(squeeze("第一行\n第二行  and  more\n\n結尾"), "第一行第二行 and more 結尾");
        assert_eq!(squeeze("  a \n b "), "a b");
    }

    #[test]
    fn shortens_at_a_sentence() {
        assert_eq!(shorten("短的", 10), "短的");
        assert_eq!(shorten("一二三四五六七。九十一二", 10), "一二三四五六七。");
        assert_eq!(shorten("一二三四五六七八九，十一", 10), "一二三四五六七八九…");
    }

    #[test]
    fn large_letters() {
        assert_eq!(verses("喜歡動手做，也喜歡把想法變成作品。"), ["喜歡動手做，", "也喜歡把想法變成作品。"]);
        assert_eq!(verses("嗨，我是 baihu，喜歡動手做。寫點東西"), ["嗨，", "我是 baihu，", "喜歡動手做。", "寫點東西"]);
        assert_eq!(verses("嗨，你好！我喜歡把想法變成作品。"), ["嗨，你好！", "我喜歡把想法變成作品。"]);
        assert_eq!(verses("他說：「好！」真的？！嗯，是的"), ["他說：", "「好！」", "真的？！", "嗯，是的"]);
        assert_eq!((verses("hello, world"), verses("")), (vec!["hello, world"], vec![""]));
    }

    #[test]
    fn groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(-1000), "-1,000");
    }
}
