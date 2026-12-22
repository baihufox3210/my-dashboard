//! A small text adventure for people who open the developer tools. `play()` starts it; after
//! that the words work on their own, without parentheses, because they are getters.

use crate::achievements::unlock;
use baihu_dom::js_sys::{Function, Object, Reflect};
use baihu_dom::wasm_bindgen::JsValue;
use baihu_dom::wasm_bindgen::closure::Closure;
use baihu_dom::web_sys::console;
use baihu_dom::window;
use std::cell::RefCell;

const TITLE: &str = "font-weight:700;font-size:15px";
const TEXT: &str = "font-size:13px";
const HINT: &str = "font-size:12px;opacity:.7";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    Gate,
    Bamboo,
    Pond,
    Shrine,
}

impl Room {
    fn describe(self) -> (&'static str, &'static str) {
        match self {
            Self::Gate => ("鳥居前", "一座朱紅色的鳥居。北邊是竹林，東邊傳來水聲。"),
            Self::Bamboo => ("竹林", "風吹過竹林沙沙作響。地上好像有什麼東西……北邊隱約可見一座小神社。"),
            Self::Pond => ("池塘", "池水清澈，倒映著月亮。一塊石頭上刻著：「baihu 喜歡油豆腐」。"),
            Self::Shrine => ("稻荷神社", "小小的神社前，一雙藍色的眼睛在暗處看著你。"),
        }
    }

    fn exits(self) -> &'static [(&'static str, Self)] {
        match self {
            Self::Gate => &[("north", Self::Bamboo), ("east", Self::Pond)],
            Self::Bamboo => &[("south", Self::Gate), ("north", Self::Shrine)],
            Self::Pond => &[("west", Self::Gate)],
            Self::Shrine => &[("south", Self::Bamboo)],
        }
    }
}

const WORDS: [&str; 9] = ["look", "north", "south", "east", "west", "take", "give", "inventory", "help"];

struct Game {
    room: Room,
    tofu: bool,
    won: bool,
}

thread_local! {
    static GAME: RefCell<Game> = const { RefCell::new(Game { room: Room::Gate, tofu: false, won: false }) };
}

type Lines = Vec<(String, &'static str)>;

impl Game {
    fn look(&self) -> Lines {
        let (title, text) = self.room.describe();
        let exits: Vec<&str> = self.room.exits().iter().map(|(way, _)| *way).collect();
        vec![(format!("📍 {title}"), TITLE), (text.into(), TEXT), (format!("出口：{}　指令：{}", exits.join("、"), WORDS.join("、")), HINT)]
    }

    fn say(&mut self, word: &str) -> Lines {
        let one = |text: &str| vec![(text.to_owned(), TEXT)];
        match word {
            "look" => self.look(),
            "help" => vec![("移動：north、south、east、west　其他：look、take、give、inventory".into(), HINT)],
            "inventory" => one(if self.tofu { "背包：油豆腐 🍥" } else { "背包：空空如也" }),
            "take" if self.room == Room::Bamboo && !self.tofu => {
                self.tofu = true;
                one("你撿起了一塊香噴噴的油豆腐 🍥（狐狸最愛的食物）")
            }
            "take" => one("這裡沒什麼能拿的。"),
            "give" if self.room != Room::Shrine => one("這裡沒有人可以給。"),
            "give" if !self.tofu => one("baihu 看了你一眼，又縮回暗處。也許該帶點牠喜歡的東西？"),
            "give" => {
                self.won = true;
                vec![
                    ("🦊 baihu 叼走了油豆腐，蹭了蹭你的手。".into(), TITLE),
                    ("牠留下一句話：「Code is cheap. Show me your prompt.」然後消失在月光裡。".into(), TITLE),
                    ("恭喜通關！回到網頁上按 ` 打開終端機，還有更多彩蛋。".into(), HINT),
                ]
            }
            way => match self.room.exits().iter().find(|(known, _)| *known == way) {
                Some((_, next)) => {
                    self.room = *next;
                    self.look()
                }
                None => one("那邊沒有路。"),
            },
        }
    }
}

fn print(lines: Lines) {
    for (text, style) in lines {
        console::log_2(&format!("%c{text}").into(), &style.into());
    }
}

pub fn start() {
    print(vec![
        ("🦊 嗨，打開開發者工具的你！".into(), TITLE),
        ("按 ` 或 Ctrl/⌘ + K 打開終端機，試試 help。\n想散步的話，在這裡輸入 play()。".into(), TEXT),
    ]);
    let play: Function = Closure::<dyn Fn() -> String>::new(play).into_js_value().into();
    let _ = Reflect::set(&window(), &"play".into(), &play);
}

fn play() -> String {
    for word in WORDS {
        let get = Closure::<dyn Fn() -> String>::new(move || {
            let (lines, won) = GAME.with_borrow_mut(|game| (game.say(word), game.won));
            print(lines);
            if won {
                unlock("console");
            }
            if won { "🦊" } else { "…" }.to_owned()
        });
        // The words only become globals once someone actually starts playing.
        let how = Object::new();
        let _ = Reflect::set(&how, &"configurable".into(), &JsValue::TRUE);
        let _ = Reflect::set(&how, &"get".into(), &get.into_js_value());
        let _ = Reflect::define_property(&window(), &word.into(), &how);
    }
    let start = Game { room: Room::Gate, tofu: false, won: false };
    print(vec![
        ("🌙 baihu 的神社，一段 Console 文字冒險".into(), TITLE),
        ("傳說月夜時，神社附近會出現一隻叫 baihu 的狐狸。去找到牠吧。".into(), TEXT),
    ]);
    print(start.look());
    GAME.set(start);
    "冒險開始！".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_to_the_shrine() {
        let mut game = Game { room: Room::Gate, tofu: false, won: false };
        assert!(game.say("south")[0].0.contains("沒有路"));
        assert!(game.say("east")[0].0.contains("池塘"));
        for word in ["west", "north", "north"] {
            game.say(word);
        }
        assert_eq!(game.room, Room::Shrine);
        game.say("give");
        assert!(!game.won);
        for word in ["south", "take", "north", "give"] {
            game.say(word);
        }
        assert!(game.won);
    }
}
