//! The backdoor on the scammers' server. Nothing is sent or executed: the files are the list
//! below, and the uploaded one is only ever shown as text.

use crate::console::{Console, Tone};
use std::cell::{Cell, RefCell};

const HOME: &str = "/var/www/html";

const FILES: [(&str, &str); 7] = [
    (
        "/var/www/html/index.php",
        "<?php\n// 假冒物流「包裹待領」的釣魚頁\n// 網址看起來像官方，其實多了一個字母\nrequire \"config.php\";\n?>",
    ),
    ("/var/www/html/config.php", "<?php\n$db_host = 'localhost';\n$db_user = 'scam_boss';\n$db_pass = 'call_165_now';   // 真的別學\n?>"),
    (
        "/var/www/html/victims.csv",
        "time,template,phone,code\n2026-11-03 21:45,7號 中獎通知,09**-***-243,(空)\n2026-11-03 21:39,3號 包裹待領,09**-***-676,不給你\n2026-11-03 21:31,1號 帳戶異常,09**-***-113,165165\n# 以上全是假的。但真實的詐騙後台，就是這樣一筆一筆收你的驗證碼。",
    ),
    ("/home/boss/money.txt", "帳上餘額：0 元\n狀態：已被警方凍結 🧊"),
    (
        "/home/boss/README_POLICE.txt",
        "給看到這裡的你：\n1. 簡訊驗證碼不給任何人。\n2. 「解除分期」「監管帳戶」「保證獲利」= 詐騙。\n3. 有疑問撥 165，或先打給家人。\n4. 不要自己駭回去 —— 未經授權入侵別人的系統一樣違法。",
    ),
    (
        "/etc/passwd",
        "root:x:0:0:root:/root:/bin/bash\nwww-data:x:33:33:www-data:/var/www:/usr/sbin/nologin\nboss:x:1000:1000:詐騙集團老闆（已落網）:/home/boss:/bin/bash",
    ),
    ("/root/flag.txt", ""),
];

const COMMANDS: [&str; 14] = ["help", "ls", "cd", "pwd", "cat", "whoami", "id", "uname", "ps", "rm", "sudo", "wget", "clear", "exit"];

struct State {
    uploaded: (String, String),
    here: String,
    wiped: bool,
}

thread_local! {
    static CONSOLE: Cell<Option<&'static Console>> = const { Cell::new(None) };
    static STATE: RefCell<State> = RefCell::new(State { uploaded: Default::default(), here: HOME.into(), wiped: false });
}

pub fn open(name: &str, content: String) {
    let console = CONSOLE.get().or_else(|| {
        CONSOLE.set(Console::new("模擬的後門", run, complete));
        CONSOLE.get()
    });
    let Some(console) = console else { return };
    console.clear();
    console.print(Tone::Strong, &format!("[+] 已上傳 {name}（{} bytes）", content.len()));
    console.print(Tone::Strong, "[+] 後門植入成功，取得 www-data 權限 😈");
    console.print(Tone::Quiet, "[i] 放心，這個 shell 只活在你的瀏覽器裡，什麼都沒有上傳，也什麼都沒有執行。輸入 help。");
    STATE.set(State { uploaded: (format!("{HOME}/{name}"), content), here: HOME.into(), wiped: false });
    ask(console);
    console.open();
}

fn ask(console: &Console) {
    STATE.with_borrow(|state| console.ask(&format!("www-data@scam-hq:{}$", state.here), false));
}

impl State {
    fn files(&self) -> impl Iterator<Item = (&str, &str)> {
        let uploaded = (self.uploaded.0.as_str(), self.uploaded.1.as_str());
        FILES.into_iter().chain([uploaded]).filter(|(path, _)| !(self.wiped && path.starts_with(HOME)))
    }

    /// What is directly inside a directory.
    fn list(&self, directory: &str) -> Vec<String> {
        let start = format!("{}/", directory.trim_end_matches('/'));
        let mut names: Vec<String> = Vec::new();
        for (path, _) in self.files() {
            let Some(rest) = path.strip_prefix(&start) else { continue };
            let name = rest.split_once('/').map_or(rest.to_owned(), |(name, _)| format!("{name}/"));
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    fn resolve(&self, target: &str) -> String {
        if target.is_empty() || target == "~" {
            return "/home/boss".into();
        }
        let full = if target.starts_with('/') { target.to_owned() } else { format!("{}/{target}", self.here) };
        let mut parts: Vec<&str> = Vec::new();
        for part in full.split('/') {
            match part {
                "" | "." => {}
                ".." => drop(parts.pop()),
                part => parts.push(part),
            }
        }
        format!("/{}", parts.join("/"))
    }
}

fn complete(typed: &str) -> Vec<String> {
    let Some((command, part)) = typed.split_once(' ') else {
        return COMMANDS.iter().filter(|command| command.starts_with(typed)).map(|command| format!("{command} ")).collect();
    };
    let (directory, start) = part.rsplit_once('/').map_or((String::new(), part), |(directory, start)| (format!("{directory}/"), start));
    STATE.with_borrow(|state| {
        let place = state.resolve(if directory.is_empty() { "." } else { &directory });
        state.list(&place).iter().filter(|name| name.starts_with(start)).map(|name| format!("{command} {directory}{name}")).collect()
    })
}

fn run(console: &'static Console, line: &str) {
    let mut words = line.split_whitespace();
    let command = words.next().unwrap_or_default();
    let rest: Vec<&str> = words.collect();
    if command == "exit" {
        return console.close();
    }
    if command == "clear" {
        return console.clear();
    }
    let answers = STATE.with_borrow_mut(|state| state.answer(command, &rest));
    for (tone, text) in answers {
        console.print(tone, &text);
    }
    ask(console);
}

impl State {
    fn answer(&mut self, command: &str, rest: &[&str]) -> Vec<(Tone, String)> {
        let first = rest.iter().find(|word| !word.starts_with('-')).copied().unwrap_or_default();
        let one = |tone, text: &str| vec![(tone, text.to_owned())];
        match command {
            "help" => one(Tone::Quiet, "可用指令：ls  cd  pwd  cat  whoami  id  uname -a  ps  rm  sudo  wget  curl  clear  exit"),
            "whoami" => one(Tone::Plain, "www-data"),
            "id" => one(Tone::Plain, "uid=33(www-data) gid=33(www-data) groups=33(www-data),165(watched-by-police)"),
            "pwd" => one(Tone::Plain, &self.here),
            "uname" => one(Tone::Plain, "Linux scam-hq 6.6.6-fraud #1 SMP PREEMPT_DYNAMIC x86_64 GNU/Linux"),
            "ps" => one(
                Tone::Plain,
                "  PID CMD\n    1 /sbin/init\n  165 police-monitor --watching=you\n  420 php-fpm: pool scam\n  666 sms-blaster --target=everyone",
            ),
            "ls" => {
                let path = if first.is_empty() { self.here.clone() } else { self.resolve(first) };
                let names = self.list(&path);
                if !names.is_empty() {
                    one(Tone::Plain, &names.join("  "))
                } else if self.wiped && path.starts_with(HOME) {
                    one(Tone::Quiet, "（空的，詐騙資料已被清除）")
                } else {
                    one(Tone::Bad, &format!("ls: {path}: 沒有這個目錄"))
                }
            }
            "cd" => {
                let path = self.resolve(first);
                if path.starts_with("/root") {
                    return one(Tone::Bad, "cd: /root: Permission denied（你只是 www-data）");
                }
                if path != "/" && path != HOME && self.list(&path).is_empty() {
                    return one(Tone::Bad, &format!("cd: {first}: 沒有這個目錄"));
                }
                self.here = path;
                Vec::new()
            }
            "cat" | "less" | "head" | "tail" => {
                let path = self.resolve(first);
                if path.starts_with("/root") {
                    return one(Tone::Bad, &format!("{command}: {path}: Permission denied。想要 flag？試試首頁的終端機 🦊"));
                }
                let found = self.files().find(|(known, _)| *known == path).map(|(_, content)| content.to_owned());
                match found {
                    Some(content) if content.is_empty() => one(Tone::Quiet, "（空檔案）"),
                    Some(content) => one(if path.ends_with("README_POLICE.txt") { Tone::Strong } else { Tone::Plain }, &content),
                    None => one(Tone::Bad, &format!("{command}: {first}: 沒有這個檔案")),
                }
            }
            "rm" if rest.iter().any(|word| word.starts_with('-') && word.contains(['r', 'R'])) => {
                self.wiped = true;
                vec![
                    (Tone::Quiet, "正在刪除被害人資料…".into()),
                    (Tone::Strong, "詐騙集團的資料已清除！".into()),
                    (Tone::Bad, "但現實中請「蒐證後報警」，不要自己駭回去：未經授權入侵他人系統一樣違法。".into()),
                ]
            }
            "rm" => one(Tone::Quiet, "rm: 加上 -rf 試試看？"),
            "sudo" => one(Tone::Bad, "www-data is not in the sudoers file. This incident will be reported to 165. 🚓"),
            "wget" | "curl" | "nc" | "bash" | "sh" | "python" | "python3" | "perl" | "php" => {
                one(Tone::Bad, &format!("{command}: 連線被拒絕。這個 shell 活在你的瀏覽器裡，伸不出去 🦊"))
            }
            _ => one(Tone::Bad, &format!("{command}: command not found")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State { uploaded: (format!("{HOME}/shell.php"), "<?php evil(); ?>".into()), here: HOME.into(), wiped: false }
    }

    fn say(state: &mut State, line: &str) -> String {
        let mut words = line.split_whitespace();
        let command = words.next().unwrap();
        state.answer(command, &words.collect::<Vec<_>>()).into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn walks_around() {
        let mut state = state();
        assert_eq!(say(&mut state, "ls"), "index.php  config.php  victims.csv  shell.php");
        assert_eq!(say(&mut state, "cat shell.php"), "<?php evil(); ?>");
        assert!(say(&mut state, "cd ../../..").is_empty());
        assert_eq!(state.here, "/");
        assert_eq!(say(&mut state, "ls"), "var/  home/  etc/  root/");
        say(&mut state, "cd home/boss/");
        assert_eq!(state.here, "/home/boss");
        assert!(say(&mut state, "cat README_POLICE.txt").contains("165"));
        assert!(say(&mut state, "cat /root/flag.txt").contains("Permission denied"));
        assert!(say(&mut state, "cd nowhere").contains("沒有這個目錄"));
    }

    #[test]
    fn deletes_the_loot() {
        let mut state = state();
        assert!(say(&mut state, "rm victims.csv").contains("-rf"));
        assert!(say(&mut state, "rm -rf *").contains("報警"));
        assert!(say(&mut state, "ls").contains("空的"));
        assert!(say(&mut state, "cat config.php").contains("沒有這個檔案"));
        assert!(say(&mut state, "ls /etc").contains("passwd"));
    }

    #[test]
    fn completes_paths() {
        STATE.set(state());
        assert_eq!(complete("cat vic"), ["cat victims.csv"]);
        assert_eq!(complete("cat /home/boss/mo"), ["cat /home/boss/money.txt"]);
        assert_eq!(complete("cd /ho"), ["cd /home/"]);
        assert_eq!(complete("who"), ["whoami "]);
    }
}
