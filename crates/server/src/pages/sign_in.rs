//! The sign-in page, and what people see who try to get past it.

use super::layout::{Head, Section, View, page};
use maud::{Html, html};

pub fn form(view: &View, username: &str, problem: &str, next: &str) -> Html {
    let head = Head::hidden(view, "管理員登入", Section::Other);
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "登入" } } }
            section.row {
                div.rail {}
                form.write.narrow method="post" action="/login" {
                    input type="hidden" name="next" value=(next);
                    label { "帳號" input name="username" required value=(username) autocomplete="username" autocapitalize="none" spellcheck="false" autofocus[username.is_empty()]; }
                    label { "密碼" input type="password" name="password" required autocomplete="current-password" autofocus[!username.is_empty()]; }
                    p.problem role="alert" { (problem) }
                    button.button { "登入" }
                }
            }
        },
    )
}

/// The answer to an injection attempt: what the statement would have been, and why it did nothing.
pub fn injection(view: &View, username: &str, password: &str, flag: Option<&str>) -> Html {
    let head = Head::hidden(view, "Bobby Tables 來了", Section::Other);
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "Bobby Tables 來了" } p.lead { "這裡的登入不會把你打的字接進 SQL，所以什麼事都沒發生。不過很高興你有試。" } } }
            section.row data-unlock="sql-injection" {
                div.rail {}
                div.prose {
                    p { "如果這個網站是這樣寫的，你就進來了：" }
                    pre data-language="sql" { code { "SELECT * FROM users\nWHERE username = '" b { (username) } "'\n  AND password = '" b { (password) } "';" } }
                    p { "實際上帳號和密碼只會被比對雜湊值。就算要查資料庫，也是用參數：" }
                    pre data-language="rust" { code { "c.query_row(\"SELECT … WHERE username = ?1\", [username], …)" } }
                    @if let Some(flag) = flag { p { "給認真的你一個獎品：" code { (flag) } } }
                    figure {
                        a href="https://xkcd.com/327/" { img src="/eggs/xkcd-327-bobby-tables.jpg" width="700" height="700" alt="xkcd 漫畫「Exploits of a Mom」：學校打電話給媽媽，因為她把兒子取名為 Robert'); DROP TABLE Students;--，害學校的學生資料全沒了。" loading="lazy"; }
                        figcaption { "xkcd 327，Exploits of a Mom（CC BY-NC 2.5）" }
                    }
                    p { a href="/login" { "回登入頁" } }
                }
            }
        },
    )
}
