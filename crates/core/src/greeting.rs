//! Spots messages that are nothing but a greeting or "特選", and the reply they get.

pub const REPLY: &str = "不要私訊我只傳個「特選」、「你好」\n這樣真的有夠沒禮貌，免費的服務不是被拿來踐踏的！\n（外面幫別人健檢都可以收1000以上，拜託拿出你們的禮貌）";

const WORDS: [&str; 31] = [
    "你好",
    "您好",
    "妳好",
    "哈囉",
    "哈啰",
    "嗨",
    "安安",
    "安",
    "hi",
    "hello",
    "hey",
    "yo",
    "在嗎",
    "在不在",
    "有人嗎",
    "有人在嗎",
    "請問",
    "請問一下",
    "學長",
    "學姊",
    "學姐",
    "學長好",
    "學姊好",
    "學姐好",
    "特選",
    "特殊選才",
    "特選生",
    "你好嗎",
    "您好嗎",
    "早安",
    "晚安",
];

/// Whether the text is made up entirely of the words above, ignoring punctuation and emoji.
pub fn is_low_effort(text: &str) -> bool {
    let core: Vec<char> = text
        .chars()
        .map(|c| match c {
            // Full-width letters and digits.
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect();
    if core.is_empty() || core.len() > 16 {
        return false;
    }
    // reachable[i]: the first i characters can be split into known words.
    let mut reachable = vec![false; core.len() + 1];
    reachable[0] = true;
    for start in 0..core.len() {
        if reachable[start] {
            for word in WORDS {
                let length = word.chars().count();
                if start + length <= core.len() && word.chars().eq(core[start..start + length].iter().copied()) {
                    reachable[start + length] = true;
                }
            }
        }
    }
    reachable[core.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greetings_only() {
        for text in ["特選", "你好", "你好！", "  嗨～ ", "你好，特選", "ＨＩ", "Hello?", "學長好 請問", "安安 👋", "在嗎"]
        {
            assert!(is_low_effort(text), "{text}");
        }
        for text in ["", "👋", "你好，我想請問特選的備審要怎麼準備", "特選考什麼", "hi there", "網站很漂亮", "history"]
        {
            assert!(!is_low_effort(text), "{text}");
        }
    }
}
