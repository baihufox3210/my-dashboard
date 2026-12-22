//! The fox that runs when there is no connection. Space, ↑ or a tap makes it jump.

use crate::achievements::unlock;
use crate::effects::{canvas, palette, screen};
use baihu_core::astro::{lit_path, moon_phase};
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{CanvasRenderingContext2d, Element, Event, HtmlDialogElement, KeyboardEvent, MouseEvent, Path2d, PointerEvent};
use baihu_dom::{Ext, Listener, Store, body, calm, frames, from_html, now, on, random, typing, within};
use std::cell::{Cell, RefCell};

const WIDTH: f64 = 720.0;
/// On a phone the whole width would make everything tiny.
const NARROW: f64 = 460.0;
const HEIGHT: f64 = 200.0;
const GROUND: f64 = 168.0;
/// Steps a second. The game runs at the same speed on every screen.
const RATE: f64 = 60.0;
const BEST: &str = "fox-runner-best";

struct Thing {
    x: f64,
    height: f64,
    width: f64,
    emoji: &'static str,
}

pub struct Run {
    width: f64,
    fox: f64,
    rising: f64,
    distance: f64,
    until_next: i32,
    things: Vec<Thing>,
}

impl Run {
    pub fn new(width: f64) -> Self {
        Self { width, fox: 0.0, rising: 0.0, distance: 0.0, until_next: 60, things: Vec::new() }
    }

    pub fn jump(&mut self) {
        if self.fox <= 0.0 {
            self.rising = 14.0;
        }
    }

    pub fn score(&self) -> u32 {
        (self.distance / 40.0) as u32
    }

    /// One step. `false` when the fox ran into something.
    pub fn step(&mut self, mut random: impl FnMut(usize) -> usize) -> bool {
        self.rising -= 0.9;
        self.fox = (self.fox + self.rising).max(0.0);
        let speed = (6.0 + self.distance / 2_500.0).min(14.0);
        self.distance += speed;
        self.until_next -= 1;
        if self.until_next <= 0 {
            let (height, width, emoji) = match random(20) {
                0..7 => (36.0, 26.0, "🌵"),
                7..13 => (26.0, 22.0, "🪨"),
                _ => (26.0, 22.0, "🍄"),
            };
            self.things.push(Thing { x: self.width, height, width, emoji });
            self.until_next = 45 + random(55) as i32 - (speed * 1.5) as i32;
        }
        for thing in &mut self.things {
            thing.x -= speed;
        }
        self.things.retain(|thing| thing.x > -40.0);
        !self.things.iter().any(|thing| thing.x < 84.0 && thing.x + thing.width > 64.0 && self.fox < thing.height - 8.0)
    }
}

struct Game {
    dialog: HtmlDialogElement,
    pen: CanvasRenderingContext2d,
    score: Element,
    hint: Element,
    run: Run,
    alive: bool,
    /// Tells the drawing loop of an earlier round to stop.
    round: u32,
    _parts: [Listener; 4],
}

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
    static ROUND: Cell<u32> = const { Cell::new(0) };
}

pub fn open(offline: bool) {
    // Losing the connection for a moment is no reason to interrupt someone.
    if offline && (typing() || calm()) || GAME.with_borrow(Option::is_some) {
        return;
    }
    unlock("dino");
    let (title, hint) = if offline {
        ("沒有網路連線", "趁網路回來前，跑一下吧。")
    } else {
        ("狐狸跑酷", "空白鍵、↑ 或點畫面來跳。")
    };
    let dialog = from_html(&format!(
        r#"<dialog class="runner" aria-label="狐狸跑酷"><header><h2>{title}</h2><p class="score"></p><button type="button">關閉</button></header><div></div><p class="hint">{hint}</p></dialog>"#
    ));
    let Some(dialog) = dialog.and_then(|dialog| dialog.dyn_into::<HtmlDialogElement>().ok()) else { return };
    let width = if screen().0 < 600.0 { NARROW } else { WIDTH };
    let (Some((picture, pen)), Some(score), Some(hint), Some(place)) =
        (canvas(width, HEIGHT), dialog.one(".score"), dialog.one(".hint"), dialog.one("div"))
    else {
        return;
    };
    place.add(&picture);
    let parts = [
        on(&dialog, "keydown", |event: KeyboardEvent| {
            if matches!(event.key().as_str(), " " | "ArrowUp") && within(&event, "button").is_none() {
                event.prevent_default();
                press();
            }
        }),
        on(&picture, "pointerdown", |event: PointerEvent| {
            event.prevent_default();
            press();
        }),
        on(&dialog, "click", |event: MouseEvent| {
            if within(&event, "button").is_some() {
                close();
            }
        }),
        on(&dialog, "close", |_: Event| close()),
    ];
    body().add(&dialog);
    let _ = dialog.show_modal();
    dialog.set("tabindex", "-1");
    Ext::focus(&**dialog);
    GAME.set(Some(Game { dialog, pen, score, hint, run: Run::new(width), alive: true, round: 0, _parts: parts }));
    begin();
}

fn close() {
    if let Some(game) = GAME.take() {
        game.dialog.close();
        game.dialog.remove();
    }
}

fn press() {
    let over = GAME.with_borrow_mut(|game| {
        let game = game.as_mut()?;
        if game.alive {
            game.run.jump();
        }
        Some(!game.alive)
    });
    if over == Some(true) {
        begin();
    }
}

fn begin() {
    let round = ROUND.get() + 1;
    ROUND.set(round);
    GAME.with_borrow_mut(|game| {
        if let Some(game) = game {
            (game.run, game.alive, game.round) = (Run::new(game.run.width), true, round);
        }
    });
    let mut last = None;
    let mut owed = 0.0;
    frames(move |at| {
        owed += (at - last.unwrap_or(at)).clamp(0.0, 100.0) / 1_000.0 * RATE;
        last = Some(at);
        GAME.with_borrow_mut(|game| {
            let Some(game) = game.as_mut().filter(|game| game.round == round) else { return false };
            while owed >= 1.0 && game.alive {
                owed -= 1.0;
                game.alive = game.run.step(random);
            }
            game.show();
            game.alive
        })
    });
}

impl Game {
    fn show(&self) {
        let (score, best) = (self.run.score(), Store::Local.get(BEST).and_then(|best| best.parse().ok()).unwrap_or(0));
        if !self.alive {
            Store::Local.set(BEST, &score.max(best).to_string());
            self.hint.say(if score > best {
                "新紀錄！按空白鍵或點畫面再來一次。"
            } else {
                "撞到了。按空白鍵或點畫面再來一次。"
            });
        }
        self.score.say(&format!("最高 {}，現在 {score}", best.max(score)));
        let (pen, width) = (&self.pen, self.run.width);
        let colours = palette();
        pen.clear_rect(0.0, 0.0, width, HEIGHT);
        pen.set_fill_style_str(colours.sky);
        pen.fill_rect(0.0, GROUND + 2.0, width, 1.5);
        if let Ok(moon) = Path2d::new_with_path_string(&lit_path(moon_phase(now()), 17.0)) {
            pen.save();
            let _ = pen.translate(width - 60.0, 40.0);
            pen.fill_with_path_2d(&moon);
            pen.restore();
        }
        pen.set_text_baseline("bottom");
        pen.set_font("32px sans-serif");
        // The emoji looks to the left.
        pen.save();
        let _ = pen.translate(76.0, 0.0);
        let _ = pen.scale(-1.0, 1.0);
        let _ = pen.fill_text("🦊", -16.0, GROUND + 3.0 - self.run.fox);
        pen.restore();
        for thing in &self.run.things {
            pen.set_font(&format!("{}px sans-serif", thing.height));
            let _ = pen.fill_text(thing.emoji, thing.x, GROUND + 3.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_still_ends_badly() {
        let mut run = Run::new(WIDTH);
        let steps = (0..1_000).take_while(|_| run.step(|_| 0)).count();
        assert!((60..200).contains(&steps), "{steps}");
    }

    #[test]
    fn jumping_in_time_does_not() {
        let mut run = Run::new(WIDTH);
        for step in 0..2_000 {
            if run.things.iter().any(|thing| (60.0..150.0).contains(&thing.x)) {
                run.jump();
            }
            assert!(run.step(|limit| limit - 1), "step {step}, score {}", run.score());
        }
        assert!(run.score() > 300);
    }

    #[test]
    fn no_jumping_in_the_air() {
        let mut run = Run::new(WIDTH);
        run.jump();
        run.step(|_| 0);
        let rising = run.rising;
        run.jump();
        assert_eq!(run.rising, rising);
    }
}
