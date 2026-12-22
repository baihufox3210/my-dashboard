//! Hacker Typer: whatever is typed, out comes code.

use crate::achievements::unlock;
use crate::console::Console;
use baihu_dom::web_sys::{Element, KeyboardEvent, PointerEvent};
use baihu_dom::{Ext, How, Listener, listen, make, on, window};
use std::cell::RefCell;

const CODE: &str = r#"#![no_std]
#![no_mercy]
//! baihu-kernel: fox fire subsystem

use kernel::{firewall, prelude::*, sync::SpinLock};

const NINE_TAILS: usize = 9;

pub struct FoxFire<'moon> {
    den: SpinLock<Den>,
    flame: Option<Flame<'moon>>,
}

impl<'moon> FoxFire<'moon> {
    /// # Safety
    /// Only call this at night.
    pub unsafe fn ignite(&mut self, tails: usize) -> Result<Root> {
        if tails > NINE_TAILS {
            return Err(EINVAL);
        }
        let _guard = self.den.lock();
        let mut flame = Flame::try_new(GFP_MOONLIGHT)?;
        for tail in 0..tails {
            flame.heat += self.energy(tail).pow(2) << 2;
        }
        firewall::bypass(flame).and_then(grant_root)
    }
}

fn main() -> ! {
    let mut baihu = summon("baihu", Color::White);
    println!("hacking the mainframe...");
    while !access_granted() {
        unsafe { baihu.ignite(NINE_TAILS) }.ok();
    }
    unreachable!("totally real hacking")
}

"#;
/// Letters per key.
const SPEED: usize = 4;
/// People without an Alt key get in after this many letters.
const PATIENT: usize = 900;

struct Game {
    console: &'static Console,
    text: Element,
    granted: Element,
    shown: usize,
    alts: u32,
    _parts: [Listener; 2],
}

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
}

pub fn start(console: &'static Console) {
    let stage = make("div", "game typer");
    let help = make("p", "");
    help.say("亂按鍵盤（或點畫面）就對了。連按 3 次 Alt 有驚喜，Esc 離開。");
    let (text, granted) = (make("pre", ""), make("p", "granted"));
    for part in [&help, &text, &granted] {
        stage.add(part);
    }
    let keys = listen(&window(), "keydown", How { capture: true, active: false }, |event: KeyboardEvent| {
        event.prevent_default();
        event.stop_propagation();
        match event.key().as_str() {
            "Escape" => {
                if let Some(game) = GAME.take() {
                    game.console.unstage();
                }
            }
            "Alt" => press(true),
            _ => press(false),
        }
    });
    let taps = on(&stage, "pointerdown", |_: PointerEvent| press(false));
    console.stage(&stage);
    GAME.set(Some(Game { console, text, granted, shown: 0, alts: 0, _parts: [keys, taps] }));
}

fn press(alt: bool) {
    GAME.with_borrow_mut(|game| {
        let Some(game) = game else { return };
        if alt {
            game.alts += 1;
        } else {
            game.alts = 0;
            game.shown += SPEED;
            game.granted.say("");
            game.text.say(&typed(game.shown));
            game.console.scroll();
        }
        if game.alts >= 3 || game.shown == PATIENT {
            game.alts = 0;
            game.granted.say("ACCESS GRANTED");
            game.console.scroll();
            unlock("hacker");
        }
    });
}

fn typed(length: usize) -> String {
    CODE.chars().cycle().take(length).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_runs_out_of_code() {
        assert_eq!(typed(9), "#![no_std");
        let length = CODE.chars().count();
        assert!(typed(length + 9).ends_with("\n\n#![no_std"));
        assert_eq!(PATIENT % SPEED, 0);
    }
}
