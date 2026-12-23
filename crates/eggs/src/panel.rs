//! A satirical copy of a phishing gang's back office. All of it is made up in the browser
//! (telephone numbers are random and masked), and every button explains how the real thing
//! works instead of doing anything.

use crate::achievements::unlock;
use crate::{shell, terminal};
use baihu_core::time::{MINUTE, day_key, local_day, taipei};
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{AudioContext, Element, Event, HtmlDialogElement, HtmlInputElement, MouseEvent, OscillatorType};
use baihu_dom::{Ext, Timer, after, every, find, from_html, now, on, pick, random, spawn, within};
use std::cell::{Cell, RefCell};

const TEMPLATES: [&str; 6] = ["7號 中獎通知", "3號 包裹待領", "1號 帳戶異常", "5號 飆股群組", "2號 健保退費", "4號 交友聊天"];
const NOTES: [&str; 12] = [
    "",
    "",
    "",
    "",
    "阿嬤說要先問孫子",
    "對方回：我在 165 上班",
    "對方把話術截圖貼上 Dcard",
    "對方反問我們要不要買保險",
    "對方說驗證碼是 123456（騙你的）",
    "對方開始傳長輩圖",
    "對方已加入防詐 LINE 官方帳號",
    "對方要我們先匯 100 元表達誠意",
];
const CODES: [&str; 6] = ["", "", "不給你", "165165", "000000", "這是假的"];
/// Rows of a table that is never empty and never grows without end.
const ROWS: usize = 18;
const MOST_ROWS: u32 = 60;
/// Clicks until the police arrive, if they do not come by themselves first.
const PATIENCE: u32 = 8;
const RAID: i32 = 45_000;

struct Lesson {
    about: &'static str,
    title: &'static str,
    text: &'static str,
}

const LESSONS: [Lesson; 9] = [
    Lesson {
        about: "done",
        title: "「已完成」就是又一個人交出了驗證碼",
        text: "真實的詐騙後台就是這樣即時看著被害人輸入資料。銀行、電商、物流與政府機關都不會用簡訊連結要你輸入驗證碼。",
    },
    Lesson {
        about: "done",
        title: "驗證碼就是你家鑰匙",
        text: "簡訊驗證碼一旦交出去，對方就能登入你的帳號、綁定支付或盜刷。任何人跟你要，都直接掛掉。",
    },
    Lesson {
        about: "view",
        title: "你點了幾次，他們都知道",
        text: "釣魚連結會記錄你點擊的次數、時間與輸入的每一個字。收到不明連結時，別點，直接到官方 App 或網站查詢。",
    },
    Lesson {
        about: "wrong",
        title: "「驗證碼錯誤，請再輸入一次」",
        text: "這是詐騙集團最愛的招數：謊稱錯誤讓你重複輸入，其實每一次都被用來登入不同的帳號或付款。",
    },
    Lesson {
        about: "delete",
        title: "刪不掉的 🚓",
        text: "資料已經被 165 全民防騙網備份了。真實世界裡，蒐證（截圖、保留簡訊與通話紀錄）比刪除重要。",
    },
    Lesson {
        about: "note",
        title: "備註：本系統已被監控",
        text: "詐騙集團會在備註裡記錄被害人的弱點：獨居、急著用錢、怕麻煩。陌生來電講到「監管帳戶」「解除分期」，就是詐騙。",
    },
    Lesson {
        about: "search",
        title: "查無資料 🎉",
        text: "你的手機號碼不在這裡，請繼續保持！記得：不明來電、+886 以外的國際號碼、要求操作 ATM 的，一律掛斷。",
    },
    Lesson {
        about: "notify",
        title: "我們不會真的跟你要通知權限 😉",
        text: "詐騙網站常要求你「允許通知」，接著就狂推假中獎、假中毒的訊息。不認識的網站，按「封鎖」。",
    },
    Lesson {
        about: "status",
        title: "在線人數：0",
        text: "其實線上的是 165 的值班人員。遇到可疑訊息，撥 165 反詐騙諮詢專線，或用「165 全民防騙網」查證。",
    },
];

const WRONG_FILE: Lesson = Lesson {
    about: "",
    title: "模板格式錯誤",
    text: "只接受「.php 模板」（誤）。真實的詐騙集團會上傳仿冒的物流、銀行網頁當作模板，網址常長得很像但多一個字母。",
};

thread_local! {
    static CLICKS: Cell<u32> = const { Cell::new(0) };
    static COMING: RefCell<Option<[Timer; 2]>> = const { RefCell::new(None) };
}

pub fn opened() {
    let Some(place) = find("[data-panel]") else { return };
    place.unset("data-panel");
    unlock("scam-buster");
    place.set_inner_html(&layout());
    refill();
    on(&place, "click", clicked).forever();
    on(&place, "change", changed).forever();
    wait_for_the_police();
}

fn layout() -> String {
    let templates: String = TEMPLATES.iter().map(|name| format!("<option>{name}</option>")).collect();
    let today = day_key(local_day(now()));
    format!(
        r#"<header><h1>实时动态 记录管理</h1><button type="button" data-lesson="status">在线 0</button><nav><a href="/">返回首页</a><button type="button" data-do="refill">刷新</button></nav></header>
<div class="tools">
<button type="button" data-lesson="done">已完成 <b data-count="done"></b></button>
<button type="button" data-lesson="wrong">未完成 <b data-count="failed"></b></button>
<button type="button" data-lesson="view">待定 <b data-count="pending"></b></button>
<button type="button" data-lesson="delete">批量删除</button>
<input type="date" value="{today}" aria-label="日期">
<select aria-label="模板"><option>全部模板</option>{templates}</select>
<input type="search" placeholder="搜索手機號" aria-label="搜索手機號">
<button type="button" class="button" data-lesson="search">搜索</button>
<button type="button" data-do="refill">重置</button>
<label class="upload">上传模板<input type="file" accept=".php,.txt,.html"></label>
<button type="button" data-do="victims">下载受害者名单.zip</button>
<label><input type="checkbox"> 声音提醒</label>
<button type="button" data-lesson="notify">开启浏览器通知</button>
<span>数据保留 720 小时</span>
</div>
<div class="records" tabindex="0" role="region" aria-label="記錄"><table><tbody></tbody></table></div>"#
    )
}

fn row(at: i64) -> String {
    let status = match random(100) {
        0..8 => "done",
        8..13 => "failed",
        _ => "pending",
    };
    let clicked = random(100) < 55;
    let code = if clicked { pick(&CODES) } else { "" };
    let note = pick(&NOTES);
    let time = taipei(at);
    let states: String = [("done", "done", "已完成"), ("failed", "wrong", "未完成"), ("pending", "view", "待定")]
        .iter()
        .map(|(name, lesson, label)| {
            let pressed = if *name == status { r#" class="on""# } else { "" };
            format!(r#"<button type="button" data-lesson="{lesson}"{pressed}>{label}</button>"#)
        })
        .collect();
    format!(
        r#"<tr data-status="{status}"><td>{}-{:02}-{:02} {:02}:{:02}</td><td>{}</td><td class="states">{states}</td><td><button type="button" data-lesson="note">添加備註</button>{}</td><td>09{}-***-{:03}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><button type="button" data-lesson="view">查看({})</button></td><td class="acts"><button type="button" data-lesson="wrong">手機號碼錯誤</button><button type="button" data-lesson="wrong">驗證碼錯誤</button><button type="button" data-lesson="delete">刪除</button></td></tr>"#,
        time.year,
        time.month,
        time.day,
        time.hour,
        time.minute,
        pick(&TEMPLATES),
        if note.is_empty() { String::new() } else { format!("<i>{note}</i>") },
        10 + random(90),
        random(1_000),
        if code.is_empty() { "(空)" } else { code },
        if clicked { "已點擊" } else { "未點擊" },
        random(7),
        if random(100) < 8 { "未收到 1" } else { "0" },
        1 + random(14),
    )
}

fn table() -> Option<Element> {
    find(".records tbody")
}

fn refill() {
    let Some(table) = table() else { return };
    let mut at = now();
    let rows: String = (0..ROWS)
        .map(|_| {
            let row = row(at);
            at -= MINUTE + random(4 * MINUTE as usize) as i64;
            row
        })
        .collect();
    table.set_inner_html(&rows);
    count();
}

fn count() {
    for (name, more) in [("done", 0), ("failed", 0), ("pending", 620)] {
        let rows = table().map_or(0, |table| table.all(&format!("[data-status={name}]")).len());
        if let Some(place) = find(&format!("[data-count={name}]")) {
            place.say(&(rows + more).to_string());
        }
    }
}

fn arrive() {
    let Some(table) = table() else { return };
    let _ = table.insert_adjacent_html("afterbegin", &row(now()));
    if let Some(new) = table.first_element_child() {
        new.class("new", true);
    }
    if table.child_element_count() > MOST_ROWS
        && let Some(last) = table.last_element_child()
    {
        last.remove();
    }
    count();
}

fn wait_for_the_police() {
    CLICKS.set(0);
    COMING.set(Some([every(4_200, arrive), after(RAID, raid)]));
}

fn clicked(event: MouseEvent) {
    if let Some(button) = within(&event, "[data-lesson]") {
        let about = button.attr("data-lesson").unwrap_or_default();
        CLICKS.set(CLICKS.get() + 1);
        if CLICKS.get() >= PATIENCE && COMING.with_borrow(Option::is_some) {
            return raid();
        }
        let lessons: Vec<&Lesson> = LESSONS.iter().filter(|lesson| lesson.about == about).collect();
        if !lessons.is_empty() {
            teach(lessons[random(lessons.len())]);
        }
        return;
    }
    match within(&event, "[data-do]").and_then(|button| button.attr("data-do")).as_deref() {
        Some("refill") => refill(),
        Some("victims") => terminal::rickroll(),
        _ => {}
    }
}

fn changed(event: Event) {
    let Some(field) = event.target().and_then(|field| field.dyn_into::<HtmlInputElement>().ok()) else { return };
    match field.type_().as_str() {
        "checkbox" if field.checked() => siren(),
        "file" => {
            if let Some(file) = field.files().and_then(|files| files.get(0)) {
                spawn(upload(file));
            }
            field.set_value("");
        }
        _ => {}
    }
}

/// Reads the file in the browser. It is never sent anywhere, stored or executed.
async fn upload(file: baihu_dom::web_sys::File) {
    let name: String =
        file.name().chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    let Ok(start) = file.slice_with_i32_and_i32(0, 64 * 1024) else { return };
    let content = JsFuture::from(start.text()).await.ok().as_ref().and_then(JsValue::as_string).unwrap_or_default().replace("\r\n", "\n");
    if content.to_lowercase().contains("<?php") {
        unlock("webshell");
        shell::open(&name.chars().take(40).collect::<String>(), content);
    } else {
        teach(&WRONG_FILE);
    }
}

fn dialog(html: &str) -> Option<HtmlDialogElement> {
    let dialog: HtmlDialogElement = from_html(html)?.dyn_into().ok()?;
    baihu_dom::body().add(&dialog);
    let _ = dialog.show_modal();
    let closed = dialog.clone();
    on(&dialog, "click", move |event: MouseEvent| {
        if within(&event, "button").is_some()
            || event.target().is_some_and(|target| target == *closed.unchecked_ref::<baihu_dom::web_sys::EventTarget>())
        {
            closed.close();
        }
    })
    .forever();
    let gone = dialog.clone();
    on(&dialog, "close", move |_: Event| gone.remove()).forever();
    Some(dialog)
}

fn teach(lesson: &Lesson) {
    dialog(&format!(
        r#"<dialog class="lesson" aria-label="反詐騙小教室"><div><h2>{}</h2><p>{}</p><button type="button" class="button">我知道了</button></div></dialog>"#,
        lesson.title, lesson.text
    ));
}

fn raid() {
    COMING.set(None);
    if let Some(open) = find("dialog.lesson[open]") {
        open.remove();
    }
    if find(".tools input[type=checkbox]").is_some_and(|box_| box_.checked()) {
        siren();
    }
    let shown = dialog(
        r#"<dialog class="raid" aria-label="165 接管"><div><p class="car" aria-hidden="true">🚓</p><h2>本後台已由 165 全民防騙網接管</h2>
<p>開玩笑的，這只是彩蛋。但真實的詐騙後台確實長這樣：他們看著被害人一筆一筆輸入手機號碼與驗證碼。</p>
<ul><li>簡訊驗證碼不給任何人，包括自稱客服、警察、檢察官的人。</li><li>不點簡訊裡的「包裹待領」「帳戶異常」「中獎」連結。</li><li>有疑問先掛斷，撥 165 或打給家人確認。</li></ul>
<p class="links"><a class="button" href="/">回到首頁</a><button type="button">繼續逛逛</button></p></div></dialog>"#,
    );
    if let Some(shown) = shown {
        on(&shown, "close", |_: Event| wait_for_the_police()).forever();
    }
}

/// Two tones, and only for people who asked for sound.
fn siren() {
    let play = || -> Result<(), JsValue> {
        let sound = AudioContext::new()?;
        let (voice, volume) = (sound.create_oscillator()?, sound.create_gain()?);
        voice.set_type(OscillatorType::Triangle);
        volume.gain().set_value(0.05);
        let start = sound.current_time();
        for step in 0..6 {
            voice.frequency().set_value_at_time(if step % 2 == 0 { 880.0 } else { 660.0 }, start + f64::from(step) * 0.22)?;
        }
        voice.connect_with_audio_node(&volume)?;
        volume.connect_with_audio_node(&sound.destination())?;
        voice.start()?;
        voice.stop_with_when(start + 1.3)?;
        on(&voice, "ended", move |_: Event| drop(sound.close())).forever();
        Ok(())
    };
    let _ = play();
}
