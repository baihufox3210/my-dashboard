//! What visitors can find on the site. Which ones someone has found is only known to their own
//! browser, under names that have been in use since the first version of the site.

pub struct Achievement {
    pub id: &'static str,
    pub emoji: &'static str,
    pub title: &'static str,
    pub how: &'static str,
    /// Depends on luck or the clock, so the certificate does not ask for it.
    pub bonus: bool,
}

/// The one for having all the others.
pub const COMPLETE: &str = "completionist";

const fn find(id: &'static str, emoji: &'static str, title: &'static str, how: &'static str) -> Achievement {
    Achievement { id, emoji, title, how, bonus: false }
}

const fn luck(id: &'static str, emoji: &'static str, title: &'static str, how: &'static str) -> Achievement {
    Achievement { id, emoji, title, how, bonus: true }
}

pub const ACHIEVEMENTS: [Achievement; 42] = [
    find("first-visit", "👋", "初次見面", "第一次來到這個網站"),
    find("reader", "📖", "讀者", "讀完第一篇文章"),
    find("bookworm", "📚", "書蟲", "讀了三篇不同的文章"),
    find("reaction", "❤️", "有感而發", "對文章按下表情回應"),
    find("guestbook", "✍️", "留下足跡", "在留言板留言"),
    find("explorer", "🧭", "探險家", "逛遍首頁、文章、作品、朋友與關於"),
    luck("night-owl", "🦉", "夜貓子", "在凌晨 0 點到 5 點之間造訪"),
    luck("full-moon", "🌕", "月圓之夜", "在滿月的晚上來訪"),
    find("dj", "🎧", "DJ", "播放網站上的音樂"),
    find("avatar-fan", "🦊", "頭像粉絲", "連續點了頭像 10 次"),
    find("developer", "🛠️", "開發人員模式", "連點左上角的 logo 7 次"),
    find("lost", "🗺️", "迷路了", "走進了不存在的頁面"),
    find("terminal", "⌨️", "駭客模式", "打開隱藏的終端機"),
    find("sudo", "🛡️", "權限不足", "在終端機嘗試 sudo"),
    find("vim", "🚪", "逃出 vim", "成功離開 vim（真的不容易）"),
    find("prompt", "🤖", "Show me your prompt", "套出了網站的系統提示詞"),
    find("matrix", "🟩", "紅藥丸", "在終端機進入 Matrix"),
    find("rickroll", "🕺", "Never gonna give you up", "被 Rick Roll 了"),
    find("ferris", "🦀", "Rust 傳教士", "說服終端機用 Rust 重寫"),
    find("rm-rf", "💥", "刪庫跑路", "在終端機執行 rm -rf /"),
    find("snake", "🐍", "貪食蛇", "在終端機吃到 10 顆果子"),
    find("hacker", "💻", "ACCESS GRANTED", "在 Hacker Typer 取得權限"),
    find("barrel-roll", "🌀", "Do a barrel roll", "讓網站轉了一圈"),
    find("six-seven", "🤷", "6 7", "six seven～（手要晃）"),
    find("thanos", "🫰", "無可避免", "彈指讓半個頁面消失"),
    find("gravity", "🍎", "牛頓", "讓整個網站掉下來"),
    find("life", "🧬", "生命遊戲", "看了 Conway 的生命遊戲"),
    find("dino", "🦖", "離線也要玩", "玩了狐狸跑酷"),
    find("zerg", "🐜", "Zerg Rush", "擊退了所有吃網頁的 o"),
    find("sus", "ඞ", "sus", "發現了冒名頂替者"),
    find("nyan", "🌈", "Nyan 狐", "讓彩虹狐狸飛過畫面"),
    find("padoru", "🎅", "PADORU PADORU", "被兩邊噴出來的 padoru 包圍"),
    find("lunar-new-year", "🧧", "恭喜你發財", "收到紅包雨"),
    find("konami", "🎮", "老玩家", "輸入了 Konami Code"),
    find("fox-runner", "🏃", "狐狸快跑", "在鍵盤上打出 fox"),
    luck("dvd-corner", "📀", "正中角落", "DVD 螢幕保護程式剛好撞進角落"),
    find("console", "⛩️", "文字冒險家", "在 Console 的文字冒險找到 baihu"),
    find("bobby-tables", "💉", "Bobby Tables", "嘗試 SQL 注入登入頁"),
    find("scam-buster", "🚓", "打詐英雄", "闖進了詐騙集團的後台"),
    find("webshell", "🐚", "後門專家", "在詐騙後台植入了（假的）後門"),
    find("scanner", "🔍", "掃描器", "找了不存在的 WordPress 或 .env"),
    find(COMPLETE, "🏆", "全成就達成", "找到了其他所有成就（加分的除外）"),
];

/// What someone needs for the certificate.
pub fn required() -> impl Iterator<Item = &'static Achievement> {
    ACHIEVEMENTS.iter().filter(|achievement| !achievement.bonus && achievement.id != COMPLETE)
}

/// Words the easter eggs show in the title font, which only has the characters it is told about.
pub const BIG_WORDS: &str = "新年快樂恭喜你發財精彩全成就達成通關證書茲證明神秘的訪客找到了網站所有彩蛋個農曆正二三四五六七八九十廿初閏baihu的網站0123456789狐狸跑酷沒有路連線詐騙集團後台長這樣";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_one_is_different() {
        for part in [|a: &Achievement| a.id, |a: &Achievement| a.emoji, |a: &Achievement| a.title, |a: &Achievement| a.how] {
            assert_eq!(ACHIEVEMENTS.iter().map(part).collect::<HashSet<_>>().len(), ACHIEVEMENTS.len());
        }
        assert_eq!(required().count(), 38);
    }
}
