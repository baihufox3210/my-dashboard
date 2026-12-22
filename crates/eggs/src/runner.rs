//! The fox that runs when there is no connection, after the dinosaur in Chrome. Space, ↑ or a
//! tap makes it start and jump.

use crate::achievements::unlock;
use crate::effects::{canvas, palette, screen};
use crate::pixels::{BUMPED, CACTUS, CLOUD, Drawing, GALLOP, LAND, MUSHROOM, ROCK, SITTING, STRETCH, TALL_CACTUS};
use baihu_core::astro::moon_phase;
use baihu_core::sky::Sky;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{CanvasRenderingContext2d, Element, Event, HtmlDialogElement, KeyboardEvent, MouseEvent, PointerEvent};
use baihu_dom::{Ext, Listener, Store, body, calm, frames, from_html, media, now, on, random, root, typing, within};
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;

const WIDTH: f64 = 720.0;
/// On a phone the whole width would make everything tiny.
const NARROW: f64 = 460.0;
const HEIGHT: f64 = 200.0;
const GROUND: f64 = 176.0;
/// The size of one square of a drawing.
const SQUARE: f64 = 2.0;
/// Where the tail of the fox is.
const FOX: f64 = 34.0;
/// What can run into something, the body and the head: from and to, to the right of the tail,
/// and how far above the ground.
const PARTS: [(f64, f64, f64); 2] = [(20.0, 58.0, 4.0), (46.0, 68.0, 24.0)];
/// Steps a second. The game runs at the same speed on every screen.
const RATE: f64 = 60.0;
/// A jump takes 31 steps, so there is always time to land and jump again.
const SHORTEST_GAP: usize = 43;
const BEST: &str = "fox-runner-best";
/// Pebbles in the ground: where, how deep and how long.
const PEBBLES: [(f64, f64, f64); 14] = [
    (12.0, 4.0, 3.0),
    (58.0, 8.0, 1.0),
    (91.0, 5.0, 2.0),
    (150.0, 9.0, 4.0),
    (196.0, 4.0, 1.0),
    (233.0, 7.0, 2.0),
    (290.0, 5.0, 5.0),
    (347.0, 10.0, 1.0),
    (381.0, 4.0, 2.0),
    (430.0, 8.0, 3.0),
    (502.0, 5.0, 1.0),
    (561.0, 9.0, 2.0),
    (618.0, 4.0, 4.0),
    (677.0, 7.0, 1.0),
];
/// How far to the right they start, as a part of the width, and how high.
const CLOUDS: [(f64, f64); 3] = [(0.24, 62.0), (0.56, 38.0), (0.92, 74.0)];

struct Thing {
    x: f64,
    drawing: &'static Drawing,
    /// How many of them stand next to each other.
    count: usize,
}

impl Thing {
    fn width(&self) -> f64 {
        (self.drawing.width() * self.count) as f64 * SQUARE
    }

    fn stops(&self, fox: f64) -> bool {
        let height = self.drawing.height() as f64 * SQUARE;
        PARTS.iter().any(|(from, to, low)| self.x + 3.0 < FOX + to && self.x + self.width() - 3.0 > FOX + from && fox + low < height)
    }
}

pub struct Run {
    width: f64,
    fox: f64,
    rising: f64,
    distance: f64,
    strides: f64,
    until_next: usize,
    things: Vec<Thing>,
}

impl Run {
    pub fn new(width: f64) -> Self {
        Self { width, fox: 0.0, rising: 0.0, distance: 0.0, strides: 0.0, until_next: 60, things: Vec::new() }
    }

    pub fn jump(&mut self) {
        if self.fox <= 0.0 {
            self.rising = 14.0;
        }
    }

    pub fn score(&self) -> u32 {
        (self.distance / 40.0) as u32
    }

    /// Someone with a narrow screen sees less of what is coming.
    fn speed(&self) -> f64 {
        (6.0 + self.distance / 2_500.0).min(self.width / 52.0)
    }

    /// One step. `false` when the fox ran into something.
    pub fn step(&mut self, mut random: impl FnMut(usize) -> usize) -> bool {
        self.rising -= 0.9;
        self.fox = (self.fox + self.rising).max(0.0);
        let speed = self.speed();
        self.distance += speed;
        self.strides += 0.1 + speed / 120.0;
        self.until_next = self.until_next.saturating_sub(1);
        if self.until_next == 0 {
            let (drawing, most): (&'static Drawing, usize) = match random(20) {
                0..8 => (&CACTUS, 3),
                8..12 => (&TALL_CACTUS, 1),
                12..16 => (&MUSHROOM, 2),
                _ => (&ROCK, 1),
            };
            let count = if speed > 7.5 { 1 + random(most) } else { 1 };
            self.things.push(Thing { x: self.width, drawing, count });
            self.until_next = SHORTEST_GAP + random(46);
        }
        for thing in &mut self.things {
            thing.x -= speed;
        }
        self.things.retain(|thing| thing.x > -thing.width());
        !self.things.iter().any(|thing| thing.stops(self.fox))
    }

    fn pose(&self) -> &'static Drawing {
        match self.fox {
            0.0 => GALLOP[self.strides as usize % GALLOP.len()],
            _ if self.rising > 0.0 => &STRETCH,
            _ => &LAND,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Waiting,
    Running,
    /// Since a moment.
    Over(i64),
}

struct Game {
    dialog: HtmlDialogElement,
    pen: CanvasRenderingContext2d,
    score: Element,
    hint: Element,
    run: Run,
    stage: Stage,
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
    let (title, why) = if offline { ("沒有網路連線", "趁網路回來前跑一下吧。") } else { ("狐狸跑酷", "") };
    let hint = format!("{why}{}開始，跑起來之後也是這樣跳。", how());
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
                if !event.repeat() {
                    press();
                }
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
    GAME.set(Some(Game { dialog, pen, score, hint, run: Run::new(width), stage: Stage::Waiting, round: 0, _parts: parts }));
    watch();
}

fn close() {
    if let Some(game) = GAME.take() {
        game.dialog.close();
        game.dialog.remove();
    }
}

/// What to do to start and to jump.
fn how() -> &'static str {
    if media("(pointer:coarse)") { "點一下畫面" } else { "按空白鍵、↑ 或點畫面" }
}

fn press() {
    let again = GAME.with_borrow_mut(|game| {
        let Some(game) = game else { return false };
        // The key that came a moment too late should not begin the next round.
        if matches!(game.stage, Stage::Over(since) if now() - since < 500) {
            return false;
        }
        let over = matches!(game.stage, Stage::Over(_));
        if game.stage != Stage::Running {
            (game.run, game.stage) = (Run::new(game.run.width), Stage::Running);
            game.hint.say(&format!("{}來跳。", how()));
        }
        game.run.jump();
        over
    });
    if again {
        watch();
    }
}

/// Moves and draws the game until the fox runs into something.
fn watch() {
    let round = ROUND.get() + 1;
    ROUND.set(round);
    GAME.with_borrow_mut(|game| {
        if let Some(game) = game {
            game.round = round;
        }
    });
    let mut last = None;
    let mut owed = 0.0;
    frames(move |at| {
        owed += (at - last.replace(at).unwrap_or(at)).clamp(0.0, 100.0) / 1_000.0 * RATE;
        GAME.with_borrow_mut(|game| {
            let Some(game) = game.as_mut().filter(|game| game.round == round) else { return false };
            while owed >= 1.0 {
                owed -= 1.0;
                if game.stage == Stage::Running && !game.run.step(random) {
                    game.stage = Stage::Over(now());
                }
            }
            game.show(at);
            !matches!(game.stage, Stage::Over(_))
        })
    });
}

impl Game {
    fn show(&self, at: f64) {
        let (score, best) = (self.run.score(), Store::Local.get(BEST).and_then(|best| best.parse().ok()).unwrap_or(0));
        if matches!(self.stage, Stage::Over(_)) {
            Store::Local.set(BEST, &score.max(best).to_string());
            self.hint.say(&format!("{}{}再來一次。", if score > best { "新紀錄！" } else { "撞到了。" }, how()));
        }
        self.score.say(&format!("最高 {}，現在 {score}", best.max(score)));
        let (pen, width) = (&self.pen, self.run.width);
        pen.clear_rect(0.0, 0.0, width, HEIGHT);
        pen.set_fill_style_str(palette().sky);
        moon(pen, width - 74.0, 46.0);
        let passed = |x: f64, share: f64, room: f64| (x - self.run.distance * share).rem_euclid(width + room) - room;
        for (x, y) in CLOUDS {
            let at = (passed(x * width, 0.12, 60.0).round(), y);
            CLOUD.cover(pen, at, SQUARE);
            CLOUD.paint(pen, at, SQUARE);
        }
        // The feet and everything that grows stand on the line, not above it.
        let floor = GROUND + SQUARE;
        for thing in &self.run.things {
            for index in 0..thing.count {
                let x = thing.x + (index * thing.drawing.width()) as f64 * SQUARE;
                thing.drawing.paint(pen, (x.round(), floor), SQUARE);
            }
        }
        let (fox, place) = match self.stage {
            Stage::Waiting => (&SITTING, (FOX, floor)),
            Stage::Running => (self.run.pose(), (FOX, floor - self.run.fox.round())),
            // Thrown back a little, so that its face can be seen.
            Stage::Over(_) => (&BUMPED, (FOX - 14.0, floor - self.run.fox.round())),
        };
        fox.cover(pen, place, SQUARE);
        pen.fill_rect(0.0, GROUND, width, SQUARE);
        for (x, deep, length) in PEBBLES {
            pen.fill_rect(passed(x, 1.0, 20.0).round(), GROUND + deep + 3.0, length * SQUARE, SQUARE);
        }
        fox.paint(pen, place, SQUARE);
        if self.stage == Stage::Waiting && at % 3_600.0 < 130.0 {
            fox.close_eyes(pen, place, SQUARE);
        }
    }
}

/// The moon as it is tonight, in squares as well.
fn moon(pen: &CanvasRenderingContext2d, x: f64, y: f64) {
    const RADIUS: i32 = 8;
    let phase = moon_phase(now());
    let shade = (phase * TAU).cos();
    // The colours are the other way round here, so the page has a dark sky when this one is light.
    let light = root().attr("data-sky").as_deref().and_then(Sky::from_key).is_none_or(|sky| matches!(sky, Sky::Dusk | Sky::Night));
    for row in -RADIUS..RADIUS {
        let half = |radius: i32| (f64::from(radius * radius) - (f64::from(row) + 0.5).powi(2)).max(0.0).sqrt().round();
        let across = |from: f64, to: f64| (x + from * SQUARE, y + f64::from(row) * SQUARE, (to - from) * SQUARE);
        let outer = half(RADIUS);
        // On a light sky the bright part stays open and the dark part is filled in.
        let (inner, (from, to)) = if light {
            let inner = half(RADIUS - 1);
            let edge = (shade * inner).round();
            (inner, if phase < 0.5 { (-inner, edge) } else { (-edge, inner) })
        } else {
            let edge = (shade * outer).round();
            (0.0, if phase < 0.5 { (edge, outer) } else { (-outer, -edge) })
        };
        if light {
            let (left, top, width) = across(-outer, outer);
            pen.fill_rect(left, top, width, SQUARE);
            let (left, top, width) = across(-inner, inner);
            pen.clear_rect(left, top, width, SQUARE);
        }
        let (left, top, width) = across(from, to);
        pen.fill_rect(left, top, width, SQUARE);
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

    /// Plays like someone who always jumps at the last moment that is still safe.
    fn play(width: f64, mut random: impl FnMut(usize) -> usize) -> u32 {
        let mut run = Run::new(width);
        for step in 0..8_000 {
            let speed = run.speed();
            let front = FOX + 68.0;
            if run.things.iter().any(|thing| (front..front + speed * 7.0).contains(&thing.x)) {
                run.jump();
            }
            assert!(run.step(&mut random), "step {step} at {speed}, score {}", run.score());
        }
        run.score()
    }

    #[test]
    fn everything_can_be_jumped_over() {
        for width in [WIDTH, NARROW] {
            for kind in 0..20 {
                // Always the shortest distance, and as many next to each other as there can be.
                assert!(
                    play(width, |limit| if limit == 20 {
                        kind
                    } else if limit < 4 {
                        limit - 1
                    } else {
                        0
                    }) > 1_000
                );
            }
            for seed in 1..40_u64 {
                let mut state = seed * 0x9e37_79b9;
                let score = play(width, |limit| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state % limit as u64) as usize
                });
                assert!(score > 1_000);
            }
        }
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

    #[test]
    fn gallops_on_the_ground_and_leaps_above_it() {
        let mut run = Run::new(WIDTH);
        let mut poses = Vec::new();
        for _ in 0..50 {
            run.step(|_| 0);
            if poses.last().is_none_or(|last| !std::ptr::eq(*last, run.pose())) {
                poses.push(run.pose());
            }
        }
        assert!(poses.len() > 6);
        run.jump();
        run.step(|_| 0);
        assert!(std::ptr::eq(run.pose(), &raw const STRETCH));
        while run.rising > 0.0 {
            run.step(|_| 0);
        }
        assert!(std::ptr::eq(run.pose(), &raw const LAND));
    }
}
