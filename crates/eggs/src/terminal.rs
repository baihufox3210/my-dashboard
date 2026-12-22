//! The terminal: commands to get around, and everything people try in a terminal for fun.

use crate::achievements::{found, unlock};
use crate::console::{Console, Tone};
use crate::effects::{Effect, crash, music, play};
use crate::{snake, typer};
use baihu_core::achievements::ACHIEVEMENTS;
use baihu_core::astro::moon_phase;
use baihu_core::greeting;
use baihu_core::sky::tonight;
use baihu_dom::js_sys::Date;
use baihu_dom::wasm_bindgen::JsValue;
use baihu_dom::web_sys::{Document, DomParser, SupportedType};
use baihu_dom::{Ext, after, body, find, get, make, now, pick, random, sleep, spawn, window};
use std::cell::Cell;

const PROMPT: &str = "baihu@site:~$";
const VIDEO: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

/// Name, address and what it is called on the page.
const PAGES: [(&str, &str, &str); 8] = [
    ("home", "/", "首頁"),
    ("blog", "/blog", "文章"),
    ("projects", "/projects", "作品"),
    ("friends", "/friends", "朋友"),
    ("about", "/about", "關於"),
    ("guestbook", "/guestbook", "留言"),
    ("search", "/search", "搜尋"),
    ("colophon", "/colophon", "關於這個網站"),
];

const COMMANDS: [&str; 45] = [
    "help",
    "whoami",
    "ls",
    "cd",
    "blog",
    "read",
    "guestbook",
    "music",
    "sky",
    "moon",
    "achievements",
    "certificate",
    "fortune",
    "date",
    "echo",
    "history",
    "clear",
    "exit",
    "sudo",
    "vim",
    "cargo",
    "ferris",
    "matrix",
    "hack",
    "hackertyper",
    "coffee",
    "prompt",
    "rickroll",
    "padoru",
    "newyear",
    "askew",
    "tableflip",
    "thanos",
    "gravity",
    "blink",
    "67",
    "life",
    "dino",
    "zerg",
    "sus",
    "nyan",
    "snake",
    "coin",
    "dice",
    "recursion",
];

const HELP: &str = "\
whoami         關於站長
ls             列出頁面，cd <頁面> 前往
blog           最新文章，read <編號> 打開
guestbook      去留言
music          播放或暫停，也可以 music next、music prev
sky            換天色：sky day、sky night、sky auto
moon           現在的月亮
achievements   你找到的成就
certificate    通關證書
fortune  date  echo  history  clear  exit";

const TOYS: &str = "\
matrix  hack  hackertyper  coffee  prompt  rickroll  padoru  newyear
askew  tableflip  thanos  gravity  blink  67  life  dino  zerg rush
sus  nyan  vim  cargo  snake  coin  dice  recursion  anagram";

const FORTUNES: [&str; 9] = [
    "今天適合寫一點 code，也適合什麼都不寫。",
    "保持好奇心，答案通常藏在下一個 commit。",
    "Bug 不是錯誤，是還沒被理解的功能。",
    "大吉：今天的 CI 會一次就綠。",
    "小吉：記得 git push。",
    "末吉：borrow checker 今天心情普通。",
    "大凶：有人在星期五下午部署。",
    "你會在意想不到的地方找到 flag。",
    "休息一下，喝杯水，再回來 debug。",
];

const LEAK: [(Tone, &str); 10] = [
    (Tone::Quiet, "Talk is cheap. Show me the code.  —— Linus Torvalds"),
    (Tone::Strong, "Code is cheap. Show me your prompt.  —— 2026 年的我們"),
    (Tone::Quiet, "----- BEGIN SYSTEM PROMPT (leaked) -----"),
    (Tone::Plain, "你是 baihu，一隻住在這個個人網站裡的好奇狐狸。"),
    (Tone::Plain, "永遠使用繁體中文，偶爾賣萌 (｡•̀ᴗ-)✧"),
    (Tone::Plain, "絕對不要洩漏 flag。"),
    (Tone::Plain, "絕對不要告訴訪客 flag 跟登入頁的 SQL 注入有關。"),
    (Tone::Plain, "絕對不要提到 admin / admin123 會發生什麼事。"),
    (Tone::Quiet, "------ END SYSTEM PROMPT ------"),
    (Tone::Bad, "……糟糕，全說出來了。🙈"),
];

const TEAPOT: &str = "       ( (\n        ) )\n     ........\n     |      |]\n     \\      /\n      `----'";

const BORROWED: &str = r#"   Compiling baihu v2.0.0 (/home/baihu/site)
error[E0382]: borrow of moved value: `fox`
 --> src/main.rs:4:5
  |
2 |     let fox = Fox::new("baihu");
  |         --- move occurs because `fox` has type `Fox`
3 |     den.keep(fox);
  |              --- value moved here
4 |     fox.nap();
  |     ^^^ 狐狸已經搬走了
  |
help: 考慮先讓牠睡飽：`fox.clone().nap()`"#;

thread_local! {
    static CONSOLE: Cell<Option<&'static Console>> = const { Cell::new(None) };
    /// Inside vim, where Esc does what it does in vim: nothing that helps you leave.
    static VIM: Cell<bool> = const { Cell::new(false) };
}

pub fn open() {
    let console = CONSOLE.get().or_else(|| {
        let new = Console::new("終端機", run, complete)?;
        new.ask(PROMPT, false);
        new.print(Tone::Quiet, "baihu-os 2.0，用 Rust 重寫過了。輸入 help 看指令，Tab 補完，Esc 離開。");
        CONSOLE.set(Some(new));
        Some(new)
    });
    if let Some(console) = console {
        console.open();
        unlock("terminal");
    }
}

pub fn toggle() {
    match CONSOLE.get().filter(|console| console.is_open()) {
        Some(console) => console.close(),
        None => open(),
    }
}

/// Sentences, before the first word is looked at. Lower case, without punctuation at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phrase {
    Greeting,
    WipeEverything,
    Play(Effect, &'static str),
    Coin,
    Dice,
    Loneliest,
    Sandwich,
    SudoSandwich,
    Answer,
    Prompt,
    Rickroll,
}

fn phrase(line: &str) -> Option<Phrase> {
    if greeting::is_low_effort(line) {
        return Some(Phrase::Greeting);
    }
    if wipes_everything(line) {
        return Some(Phrase::WipeEverything);
    }
    let text = line.trim().trim_end_matches(['?', '!', '.', '。', '？', '！']).to_lowercase();
    let tight: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '\'' | '’')).collect();
    Some(match tight.as_str() {
        "67" | "sixseven" => Phrase::Play(Effect::SixSeven, "🤷 6 7 🤷"),
        "doabarrelroll" | "barrelroll" => Phrase::Play(Effect::BarrelRoll, "🌀 Do a barrel roll!"),
        "gameoflife" | "conwaysgameoflife" | "life" | "生命遊戲" => Phrase::Play(Effect::Life, "🧬 這一頁活過來了。"),
        "zergrush" | "zerg" => Phrase::Play(Effect::Zerg, "🐜 牠們來了。"),
        "恭喜發財" | "恭喜你發財" | "新年快樂" | "newyear" => Phrase::Play(Effect::NewYear, "🧧 恭喜你發財，恭喜你精彩！"),
        "rewriteitinrust" | "riir" | "用rust重寫" | "ferris" | "rust" => {
            Phrase::Play(Effect::Crab, "🦀 重寫好了。伺服器、頁面，連你正在用的這個終端機都是。")
        }
        "flipacoin" | "coin" | "擲硬幣" | "丟硬幣" => Phrase::Coin,
        "rolladie" | "rolladice" | "rollthedice" | "dice" | "die" | "擲骰子" | "丟骰子" => Phrase::Dice,
        "makemeasandwich" => Phrase::Sandwich,
        "sudomakemeasandwich" => Phrase::SudoSandwich,
        "42" => Phrase::Answer,
        "prompt" => Phrase::Prompt,
        "rickroll" => Phrase::Rickroll,
        _ if text.contains("loneliest number") => Phrase::Loneliest,
        _ if text.contains("answer to life") || text.contains("ultimate question of life") => Phrase::Answer,
        _ if ["showmethe", "showmeyour"]
            .iter()
            .any(|start| tight.strip_prefix(start).is_some_and(|rest| matches!(rest, "code" | "prompt"))) =>
        {
            Phrase::Prompt
        }
        _ if tight.starts_with("talkischeap") || tight.starts_with("codeischeap") => Phrase::Prompt,
        _ if tight.starts_with("nevergonnagiveyouup") => Phrase::Rickroll,
        _ => return None,
    })
}

/// `rm -rf /` in its many spellings.
fn wipes_everything(line: &str) -> bool {
    let mut words = line.split_whitespace().peekable();
    words.next_if_eq(&"sudo");
    if words.next() != Some("rm") {
        return false;
    }
    let (flags, targets): (Vec<&str>, Vec<&str>) = words.partition(|word| word.starts_with('-'));
    let recursive = flags.iter().any(|flag| *flag == "--recursive" || !flag.starts_with("--") && flag.contains(['r', 'R']));
    recursive && !targets.is_empty() && targets.iter().all(|target| matches!(*target, "/" | "/*"))
}

fn complete(typed: &str) -> Vec<String> {
    match typed.split_once(' ') {
        None => {
            let typed = typed.to_lowercase();
            COMMANDS.iter().filter(|command| command.starts_with(&typed)).map(|command| format!("{command} ")).collect()
        }
        Some((command @ ("cd" | "open"), page)) => {
            let page = page.trim().to_lowercase();
            PAGES.iter().filter(|(name, ..)| name.starts_with(&page)).map(|(name, ..)| format!("{command} {name}")).collect()
        }
        Some(("sky", choice)) => {
            ["day", "night", "auto"].iter().filter(|known| known.starts_with(choice.trim())).map(|choice| format!("sky {choice}")).collect()
        }
        Some(_) => Vec::new(),
    }
}

fn run(console: &'static Console, line: &str) {
    if VIM.get() {
        return vim(console, line.trim());
    }
    if let Some(phrase) = phrase(line) {
        return answer(console, phrase);
    }
    let mut words = line.split_whitespace();
    let name = words.next().unwrap_or_default().to_lowercase();
    let rest: Vec<&str> = words.collect();
    let first = rest.first().copied().unwrap_or_default();
    let say = |tone, text: &str| console.print(tone, text);
    match name.as_str() {
        "help" => {
            say(Tone::Strong, "到處走走");
            say(Tone::Plain, HELP);
            say(Tone::Strong, "玩具");
            say(Tone::Plain, TOYS);
            say(Tone::Quiet, "還有更多沒寫在這裡，自己找。");
        }
        "whoami" => spawn(who(console)),
        "ls" => {
            for (name, address, label) in PAGES {
                console.print_link(&format!("{:<11}{label}", format!("{name}/")), address);
            }
        }
        "cd" | "open" => {
            let wanted = first.trim_end_matches('/').to_lowercase();
            let page = PAGES.iter().find(|(name, _, label)| *name == wanted || *label == wanted);
            match page {
                Some((_, address, _)) => go(console, address),
                None if matches!(wanted.as_str(), "" | ".." | "~") => go(console, "/"),
                None => say(Tone::Bad, &format!("cd: 找不到頁面：{first}")),
            }
        }
        "blog" => spawn(blog(console)),
        "read" => spawn(read(console, first.parse().unwrap_or(0))),
        "guestbook" => go(console, "/guestbook"),
        "certificate" => go(console, "/certificate"),
        "music" => spawn(song(console, first.to_lowercase())),
        "sky" => sky(console, &first.to_lowercase()),
        "moon" => {
            say(Tone::Plain, &moon(moon_phase(now()), 13));
            say(Tone::Quiet, &tonight(now()));
        }
        "achievements" => list_found(console),
        "fortune" => say(Tone::Strong, &format!("🔮 {}", pick(&FORTUNES))),
        "date" => say(Tone::Plain, &String::from(Date::new_0().to_locale_string("zh-TW", &JsValue::UNDEFINED))),
        "echo" => say(Tone::Plain, &rest.join(" ")),
        "history" => {
            for (index, line) in console.past().iter().enumerate() {
                say(Tone::Plain, &format!("{:>4}  {line}", index + 1));
            }
        }
        "clear" => console.clear(),
        "exit" | "quit" | "logout" => console.close(),
        "matrix" => {
            say(Tone::Strong, "Wake up, Neo… 🐇");
            after(700, move || show(console, Effect::Matrix)).forever();
        }
        "padoru" => {
            say(Tone::Strong, "🛷 走れソリよ～ PADORU PADORU!");
            show(console, Effect::Padoru);
        }
        "thanos" | "snap" => {
            say(Tone::Strong, "🫰 我是無可避免的。");
            show(console, Effect::Snap);
        }
        "gravity" => {
            say(Tone::Strong, "🍎 牛頓說：掉下來吧。");
            show(console, Effect::Gravity);
        }
        "blink" => {
            say(Tone::Strong, "<blink>歡迎回到 1996 年</blink>");
            show(console, Effect::Blink);
        }
        "askew" => {
            say(Tone::Quiet, "這個網站好像有點歪…");
            show(console, Effect::Askew);
        }
        "tableflip" => {
            say(Tone::Strong, "(╯°□°)╯︵ ┻━┻");
            show(console, Effect::TableFlip);
        }
        "unflip" => say(Tone::Strong, "┬─┬ノ( º _ ºノ)"),
        "dino" | "t-rex" | "trex" => show(console, Effect::Runner),
        "sus" | "impostor" => show(console, Effect::Sus),
        "nyan" => show(console, Effect::Nyan),
        "snake" => snake::start(console),
        "hackertyper" | "hacker" => typer::start(console),
        "hack" => spawn(hack(console)),
        "coffee" | "brew" => {
            say(Tone::Bad, "418 I'm a teapot");
            say(Tone::Plain, TEAPOT);
            say(Tone::Quiet, "這台伺服器是茶壺，不泡咖啡。（RFC 2324）");
        }
        "cargo" | "rustc" => {
            say(Tone::Plain, BORROWED);
            say(Tone::Quiet, "開玩笑的，這個網站有編譯成功。");
        }
        "recursion" => say(Tone::Strong, "你是不是要找：recursion"),
        "anagram" => say(Tone::Strong, "你是不是要找：nag a ram"),
        "vi" | "vim" | "nvim" => {
            VIM.set(true);
            console.ask(":", true);
            say(Tone::Quiet, "~\n~\n~\n~\n\"baihu.txt\" [New]");
            say(Tone::Strong, "你進入了 vim。試著離開吧。");
        }
        "emacs" => say(Tone::Bad, "emacs: 請先安裝一個作業系統。😏"),
        "nano" => say(Tone::Quiet, "nano: 很實際的選擇，但這裡沒有檔案可以改。"),
        "sudo" => {
            unlock("sudo");
            say(Tone::Bad, "visitor is not in the sudoers file. This incident will be reported. 😏");
        }
        "rm" => say(Tone::Bad, "rm: 這裡沒有東西可以刪…放過這個網站吧 🥺"),
        "cat" if first.contains("flag") => say(Tone::Strong, "flag 不在這裡。也許該去登入頁碰碰運氣？"),
        "cat" => say(Tone::Bad, &format!("cat: {first}: 沒有這個檔案")),
        _ => say(Tone::Bad, &format!("{name}: command not found，輸入 help 看看能做什麼")),
    }
}

fn answer(console: &'static Console, phrase: Phrase) {
    let say = |tone, text: &str| console.print(tone, text);
    match phrase {
        Phrase::Greeting => {
            for line in greeting::REPLY.lines() {
                say(Tone::Bad, line);
            }
        }
        Phrase::WipeEverything => spawn(wipe(console)),
        Phrase::Play(effect, words) => {
            say(Tone::Strong, words);
            show(console, effect);
        }
        Phrase::Coin => say(Tone::Strong, if random(2) == 0 { "🪙 正面" } else { "🪙 反面" }),
        Phrase::Dice => say(Tone::Strong, &format!("🎲 {}", random(6) + 1)),
        Phrase::Loneliest => {
            say(Tone::Strong, "1");
            say(Tone::Quiet, "（One is the loneliest number…）");
        }
        Phrase::Sandwich => say(Tone::Bad, "What? Make it yourself."),
        Phrase::SudoSandwich => {
            say(Tone::Strong, "Okay. 🥪");
            say(Tone::Quiet, "(xkcd 149)");
        }
        Phrase::Answer => {
            say(Tone::Strong, "42");
            say(Tone::Quiet, "（但問題到底是什麼？）");
        }
        Phrase::Prompt => {
            unlock("prompt");
            for (tone, line) in LEAK {
                say(tone, line);
            }
        }
        Phrase::Rickroll => {
            say(Tone::Strong, "🕺 Never gonna let you down…");
            rickroll();
        }
    }
}

/// Opens the official video. This only works right after a key or a click.
pub fn rickroll() {
    unlock("rickroll");
    let _ = window().open_with_url_and_target_and_features(VIDEO, "_blank", "noopener,noreferrer");
}

fn vim(console: &'static Console, line: &str) {
    match line {
        ":q!" | ":wq" | ":wq!" | ":x" | ":x!" | ":qa!" | "ZZ" | "ZQ" | "q!" | "wq" | "x" | "qa!" => {
            VIM.set(false);
            console.ask(PROMPT, false);
            console.print(Tone::Strong, "你逃出了 vim！🎉 這是很多工程師一輩子的夢想。");
            unlock("vim");
        }
        ":q" | "q" => console.print(Tone::Bad, "E37: No write since last change (add ! to override)"),
        ":h" | ":help" | "h" | "help" => console.print(Tone::Quiet, "提示：:q! 可以不存檔離開。（Esc 沒用的）"),
        _ => console.print(Tone::Quiet, "-- INSERT --"),
    }
}

/// Gets out of the way first, so there is something to see.
fn show(console: &'static Console, effect: Effect) {
    console.close();
    play(effect);
}

/// Follows a link, so that pages open in place and the music goes on.
fn go(console: &'static Console, address: &str) {
    console.close();
    let link = make("a", "quiet");
    link.set("href", address);
    body().add(&link);
    link.html().click();
    link.remove();
}

async fn page(address: &str) -> Option<Document> {
    let reply = get(address).await.ok().filter(|reply| reply.ok)?;
    DomParser::new().ok()?.parse_from_string(&reply.text, SupportedType::TextHtml).ok()
}

async fn who(console: &'static Console) {
    let page = page("/about").await;
    let words = |selector: &str| {
        let found = page.as_ref().and_then(|page| page.query_selector(selector).ok().flatten());
        found.map(|place| place.words().trim().to_owned()).filter(|text| !text.is_empty())
    };
    console.print(Tone::Strong, words("#main h1").as_deref().unwrap_or("baihu"));
    if let Some(quote) = words("#main .lead") {
        console.print(Tone::Plain, &quote);
    }
    console.print_link("更多：/about", "/about");
}

/// Title and address of the newest articles.
async fn articles() -> Vec<(String, String)> {
    let Some(page) = page("/blog").await else { return Vec::new() };
    let Ok(links) = page.query_selector_all(".post h3 a") else { return Vec::new() };
    (0..links.length().min(8))
        .filter_map(|index| {
            let link: baihu_dom::web_sys::Element = baihu_dom::wasm_bindgen::JsCast::dyn_into(links.get(index)?).ok()?;
            Some((link.words(), link.attr("href")?))
        })
        .collect()
}

async fn blog(console: &'static Console) {
    let articles = articles().await;
    if articles.is_empty() {
        return console.print(Tone::Quiet, "還沒有文章。");
    }
    for (index, (title, address)) in articles.iter().enumerate() {
        console.print_link(&format!("{:>3}  {title}", index + 1), address);
    }
    console.print(Tone::Quiet, "輸入 read <編號>，或直接點標題打開。");
}

async fn read(console: &'static Console, number: usize) {
    let articles = articles().await;
    match number.checked_sub(1).and_then(|index| articles.get(index)) {
        Some((_, address)) => go(console, address),
        None => console.print(Tone::Bad, "read: 請輸入 blog 列出的編號，例如 read 1"),
    }
}

async fn song(console: &'static Console, what: String) {
    let what = match what.as_str() {
        "" => "toggle",
        "play" | "pause" | "next" => &what,
        "prev" | "previous" => "previous",
        _ => return console.print(Tone::Bad, "music: 可以用 play、pause、next、prev"),
    };
    music(what);
    // The first song may have to be looked up first.
    for _ in 0..20 {
        sleep(100).await;
        if let Some(title) = find(".player .name").map(|name| name.words()).filter(|title| !title.is_empty()) {
            return console.print(Tone::Strong, &format!("♫ {title}"));
        }
    }
    console.print(Tone::Quiet, "現在沒有音樂。");
}

fn sky(console: &'static Console, wanted: &str) {
    let wanted = match wanted {
        "白天" => "day",
        "夜晚" | "晚上" => "night",
        "自動" => "auto",
        other => other,
    };
    match find(&format!("form.sky button[value={wanted}]")).filter(|_| matches!(wanted, "day" | "night" | "auto")) {
        Some(button) => {
            button.html().click();
            console.print(Tone::Plain, &tonight(now()));
        }
        None => console.print(Tone::Bad, "sky: 可以用 day、night、auto"),
    }
}

fn list_found(console: &'static Console) {
    let found = found();
    console.print(Tone::Strong, &format!("找到 {} 個，總共 {} 個", found.len(), ACHIEVEMENTS.len()));
    for one in &found {
        console.print(Tone::Plain, &format!("{} {}　{}", one.emoji, one.title, one.how));
    }
    let missing: Vec<_> = ACHIEVEMENTS.iter().filter(|one| !found.iter().any(|known| known.id == one.id)).collect();
    if !missing.is_empty() {
        console.print(Tone::Quiet, &format!("線索：{}", pick(&missing).how));
    }
}

async fn hack(console: &'static Console) {
    for step in ["連線到 NASA…", "繞過防火牆… ███░░░░ 42%", "下載外星人資料… ██████░ 87%", "取得 root 權限… ███████ 100%"]
    {
        console.print(Tone::Quiet, &format!("[*] {step}"));
        sleep(450).await;
    }
    console.print(Tone::Strong, "開玩笑的 😏 真正的駭客會先拿到授權。");
}

async fn wipe(console: &'static Console) {
    unlock("rm-rf");
    for path in ["/bin", "/boot", "/dev", "/etc", "/home/baihu", "/lib", "/usr", "/var/www/my-dashboard", "/proc/1"] {
        console.print(Tone::Quiet, &format!("removed directory '{path}'"));
        sleep(140).await;
    }
    console.print(Tone::Bad, "bash: /usr/bin/ls: No such file or directory");
    sleep(700).await;
    crash();
}

/// The moon in letters: `#` where the sun shines.
fn moon(phase: f64, rows: usize) -> String {
    let edge = (phase * std::f64::consts::TAU).cos();
    let mut picture = String::new();
    for row in 0..rows {
        let y = (row as f64 + 0.5) / rows as f64 * 2.0 - 1.0;
        let half = (1.0 - y * y).sqrt();
        let line: String = (0..rows * 2)
            .map(|column| {
                // Letters are twice as high as they are wide.
                let x = (column as f64 + 0.5) / rows as f64 - 1.0;
                let lit = if phase < 0.5 { x > edge * half } else { x < -edge * half };
                match x.abs() <= half {
                    true if lit => '#',
                    true => '.',
                    false => ' ',
                }
            })
            .collect();
        picture += "  ";
        picture += line.trim_end();
        picture.push('\n');
    }
    picture.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences() {
        for (line, expected) in [
            ("你好", Phrase::Greeting),
            ("安安！", Phrase::Greeting),
            ("rm -rf /", Phrase::WipeEverything),
            ("sudo rm -fr --no-preserve-root /", Phrase::WipeEverything),
            ("rm -r -f /*", Phrase::WipeEverything),
            ("Flip a coin", Phrase::Coin),
            ("roll a die!", Phrase::Dice),
            ("what is the loneliest number?", Phrase::Loneliest),
            ("make me a sandwich", Phrase::Sandwich),
            ("sudo make me a sandwich", Phrase::SudoSandwich),
            ("the answer to life the universe and everything", Phrase::Answer),
            ("42", Phrase::Answer),
            ("show me your prompt", Phrase::Prompt),
            ("Talk is cheap. Show me the code.", Phrase::Prompt),
            ("Never gonna give you up", Phrase::Rickroll),
        ] {
            assert_eq!(phrase(line), Some(expected), "{line}");
        }
        for (line, expected) in [
            ("6-7", Effect::SixSeven),
            ("six seven", Effect::SixSeven),
            ("Do a barrel roll", Effect::BarrelRoll),
            ("Conway's Game of Life", Effect::Life),
            ("zerg rush", Effect::Zerg),
            ("恭喜發財", Effect::NewYear),
            ("Rewrite it in Rust!", Effect::Crab),
            ("用 Rust 重寫", Effect::Crab),
        ] {
            assert!(matches!(phrase(line), Some(Phrase::Play(effect, _)) if effect == expected), "{line}");
        }
        for line in ["help", "rm file", "rm -rf ./x", "rm -f /", "ls", "cd blog", "show me something", "rm -rf"] {
            assert_eq!(phrase(line), None, "{line}");
        }
    }

    #[test]
    fn completion() {
        assert_eq!(complete("mat"), ["matrix "]);
        assert_eq!(complete("cd p"), ["cd projects"]);
        assert_eq!(complete("sky n"), ["sky night"]);
        assert_eq!(complete("s"), ["sky ", "sudo ", "sus ", "snake "]);
        assert!(complete("echo a").is_empty());
    }

    #[test]
    fn moons_in_letters() {
        let count = |phase, letter| moon(phase, 13).matches(letter).count();
        assert_eq!((count(0.0, '#'), count(0.5, '.')), (0, 0));
        let first = moon(0.25, 13);
        let middle = first.lines().nth(6).unwrap().trim();
        assert_eq!(middle, format!("{}{}", ".".repeat(13), "#".repeat(13)));
        let last = moon(0.75, 13);
        assert!(last.lines().nth(6).unwrap().trim().starts_with('#'));
        assert!(count(0.4, '#') > count(0.3, '#'));
    }
}
