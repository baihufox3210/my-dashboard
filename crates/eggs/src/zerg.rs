//! A swarm of small o's that eats the page. Each one takes three clicks.

use crate::achievements::unlock;
use crate::effects::{screen, things};
use baihu_dom::web_sys::{Element, KeyboardEvent, PointerEvent};
use baihu_dom::{Ext, Listener, after, body, frames, from_html, make, on, random, window, within};
use std::cell::RefCell;

const SWARM: u32 = 30;
const BITES: f64 = 12.0;
const SPEED: f64 = 110.0;

struct Zergling {
    element: Element,
    at: (f64, f64),
    life: u8,
    /// Which part of the page it is after.
    target: usize,
}

struct Food {
    element: Element,
    health: f64,
}

struct Game {
    layer: Element,
    score: Element,
    swarm: Vec<Zergling>,
    food: Vec<Food>,
    spawned: u32,
    killed: u32,
    since: f64,
    _parts: [Listener; 2],
}

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
}

pub fn start() {
    end();
    let Some(layer) = from_html(r#"<div class="egg zerg"><p role="status"></p></div>"#) else { return };
    let Some(score) = layer.one("p") else { return };
    let food: Vec<Food> = things().into_iter().map(|element| Food { element, health: 100.0 }).collect();
    if food.is_empty() {
        return;
    }
    let parts = [
        on(&layer, "pointerdown", |event: PointerEvent| {
            if let Some(hit) = within(&event, "button") {
                strike(&hit);
            }
        }),
        on(&window(), "keydown", |event: KeyboardEvent| {
            if event.key() == "Escape" {
                end();
            }
        }),
    ];
    body().add(&layer);
    GAME.set(Some(Game { layer, score, swarm: Vec::new(), food, spawned: 0, killed: 0, since: 0.0, _parts: parts }));
    let mut last = None;
    frames(move |at| {
        let passed = (at - last.unwrap_or(at)).clamp(0.0, 50.0) / 1_000.0;
        last = Some(at);
        let result = GAME.with_borrow_mut(|game| game.as_mut().map(|game| game.step(passed)));
        match result {
            Some(None) => true,
            Some(Some(won)) => {
                if won {
                    unlock("zerg");
                }
                after(3_200, end).forever();
                false
            }
            None => false,
        }
    });
}

fn end() {
    if let Some(game) = GAME.take() {
        for food in &game.food {
            food.element.css("opacity", "");
        }
        game.layer.remove();
    }
}

fn strike(hit: &Element) {
    GAME.with_borrow_mut(|game| {
        let Some(game) = game else { return };
        let Some(index) = game.swarm.iter().position(|one| one.element == *hit) else { return };
        let one = &mut game.swarm[index];
        one.life -= 1;
        one.element.css("opacity", &format!("{:.2}", 0.2 + f64::from(one.life) * 0.27));
        if one.life == 0 {
            one.element.remove();
            game.swarm.remove(index);
            game.killed += 1;
        }
    });
}

impl Game {
    /// Whether it was won, once it is over.
    fn step(&mut self, passed: f64) -> Option<bool> {
        self.since += passed;
        if self.spawned < SWARM && self.since > 0.38 {
            self.since = 0.0;
            self.spawned += 1;
            let element = make("button", "");
            element.set("type", "button");
            element.set("aria-label", "Zergling");
            element.say("o");
            self.layer.add(&element);
            let (width, _) = screen();
            self.swarm.push(Zergling { element, at: (random(width as usize) as f64, -20.0), life: 3, target: random(self.food.len()) });
        }
        for one in &mut self.swarm {
            if self.food[one.target].health <= 0.0 {
                let left: Vec<usize> = (0..self.food.len()).filter(|index| self.food[*index].health > 0.0).collect();
                let Some(target) = left.get(random(left.len())) else { continue };
                one.target = *target;
            }
            let food = &mut self.food[one.target];
            let place = food.element.get_bounding_client_rect();
            let (dx, dy) = (place.left() + place.width() / 2.0 - one.at.0, place.top() + place.height() / 2.0 - one.at.1);
            let distance = dx.hypot(dy);
            if distance > 30.0 {
                one.at.0 += dx / distance * passed * SPEED;
                one.at.1 += dy / distance * passed * SPEED;
            } else {
                food.health = (food.health - passed * BITES).max(0.0);
                food.element.css("opacity", &format!("{:.2}", food.health / 100.0));
            }
            one.element.css("translate", &format!("{:.1}px {:.1}px", one.at.0 - 16.0, one.at.1 - 16.0));
        }
        let over = if self.food.iter().all(|food| food.health <= 0.0) {
            Some(false)
        } else if self.spawned == SWARM && self.swarm.is_empty() {
            Some(true)
        } else {
            None
        };
        let comment = match over {
            Some(true) => "GG！網站守住了 🎉",
            Some(false) => "網站被吃光了 😱",
            None => "每個 o 點三下，Esc 投降",
        };
        self.score.say(&format!("擊退 {}／{SWARM}　{comment}", self.killed));
        over
    }
}
