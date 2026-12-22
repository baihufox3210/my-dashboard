//! Snake, played in the terminal with the arrow keys, WASD, or by swiping.

use crate::achievements::unlock;
use crate::console::{Console, Tone};
use crate::effects::{canvas, colours};
use baihu_dom::web_sys::{CanvasRenderingContext2d, KeyboardEvent, PointerEvent};
use baihu_dom::{Ext, How, Listener, Timer, every, listen, make, on, random, window};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

const COLUMNS: i32 = 26;
const ROWS: i32 = 12;
const CELL: f64 = 20.0;
const WANTED: u32 = 10;

type Place = (i32, i32);

pub struct Snake {
    /// The head comes first.
    body: VecDeque<Place>,
    food: Place,
    way: Place,
    next: Place,
    score: u32,
}

impl Snake {
    pub fn new() -> Self {
        Self { body: [(6, 6), (5, 6), (4, 6)].into(), food: (14, 6), way: (1, 0), next: (1, 0), score: 0 }
    }

    /// Turning back into itself is not possible.
    pub fn turn(&mut self, way: Place) {
        if way != (-self.way.0, -self.way.1) {
            self.next = way;
        }
    }

    /// One step, through the walls if need be. `false` when it bit itself.
    pub fn step(&mut self, mut random: impl FnMut(i32) -> i32) -> bool {
        self.way = self.next;
        let head = self.body[0];
        let next = ((head.0 + self.way.0).rem_euclid(COLUMNS), (head.1 + self.way.1).rem_euclid(ROWS));
        if self.body.contains(&next) {
            return false;
        }
        self.body.push_front(next);
        if next == self.food {
            self.score += 1;
            while self.body.contains(&self.food) {
                self.food = (random(COLUMNS), random(ROWS));
            }
        } else {
            self.body.pop_back();
        }
        true
    }
}

struct Game {
    console: &'static Console,
    snake: Snake,
    pen: CanvasRenderingContext2d,
    score: baihu_dom::web_sys::Element,
    _parts: (Timer, [Listener; 3]),
}

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
    static TOUCHED: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
}

pub fn start(console: &'static Console) {
    let (width, height) = (f64::from(COLUMNS) * CELL, f64::from(ROWS) * CELL);
    let Some((board, pen)) = canvas(width, height) else { return };
    let stage = make("div", "game");
    let score = make("p", "");
    stage.add(&score);
    stage.add(&board);
    board.set("style", &format!("aspect-ratio:{COLUMNS}/{ROWS};max-width:{width}px"));
    let keys = listen(&window(), "keydown", How { capture: true, active: false }, |event: KeyboardEvent| {
        let way = match event.key().to_lowercase().as_str() {
            "arrowup" | "w" => (0, -1),
            "arrowdown" | "s" => (0, 1),
            "arrowleft" | "a" => (-1, 0),
            "arrowright" | "d" => (1, 0),
            "escape" | "q" => return leave(&event),
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        turn(way);
    });
    let down = on(&stage, "pointerdown", |event: PointerEvent| {
        TOUCHED.set(Some((event.client_x().into(), event.client_y().into())));
    });
    let up = on(&window(), "pointerup", |event: PointerEvent| {
        let Some((x, y)) = TOUCHED.take() else { return };
        let (dx, dy) = (f64::from(event.client_x()) - x, f64::from(event.client_y()) - y);
        if dx.hypot(dy) > 12.0 {
            turn(if dx.abs() > dy.abs() { (dx.signum() as i32, 0) } else { (0, dy.signum() as i32) });
        }
    });
    console.stage(&stage);
    let parts = (every(120, tick), [keys, down, up]);
    GAME.set(Some(Game { console, snake: Snake::new(), pen, score, _parts: parts }));
    draw();
}

fn leave(event: &KeyboardEvent) {
    event.prevent_default();
    event.stop_propagation();
    end("🐍 離開 snake");
}

fn turn(way: Place) {
    GAME.with_borrow_mut(|game| {
        if let Some(game) = game {
            game.snake.turn(way);
        }
    });
}

fn tick() {
    let Some((alive, score)) = GAME.with_borrow_mut(|game| {
        let snake = &mut game.as_mut()?.snake;
        Some((snake.step(|limit| random(limit as usize) as i32), snake.score))
    }) else {
        return;
    };
    if score >= WANTED {
        unlock("snake");
    }
    if alive { draw() } else { end(&format!("🐍 咬到自己了，吃到 {score} 顆果子。再玩一次：snake")) }
}

fn end(message: &str) {
    if let Some(game) = GAME.take() {
        game.console.unstage();
        game.console.print(Tone::Strong, message);
    }
}

fn draw() {
    let colours = colours();
    GAME.with_borrow(|game| {
        let Some(game) = game else { return };
        let Snake { body, food, score, .. } = &game.snake;
        game.score.say(&format!("吃到 {score} 顆。方向鍵、WASD 或滑動來轉彎，Esc 離開。"));
        let pen = &game.pen;
        let square = |(column, row): Place, side: f64| {
            let edge = (CELL - side) / 2.0;
            pen.fill_rect(f64::from(column) * CELL + edge, f64::from(row) * CELL + edge, side, side);
        };
        pen.set_fill_style_str(&colours.ink);
        pen.fill_rect(0.0, 0.0, f64::from(COLUMNS) * CELL, f64::from(ROWS) * CELL);
        pen.set_fill_style_str(&colours.sky);
        pen.set_global_alpha(0.3);
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                square((column, row), 2.0);
            }
        }
        pen.set_global_alpha(1.0);
        for part in body {
            square(*part, CELL - 3.0);
        }
        pen.begin_path();
        let middle = |at: i32| (f64::from(at) + 0.5) * CELL;
        let _ = pen.arc(middle(food.0), middle(food.1), CELL * 0.34, 0.0, std::f64::consts::TAU);
        pen.fill();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eats_and_grows() {
        let mut snake = Snake::new();
        for _ in 0..8 {
            assert!(snake.step(|_| 0));
        }
        assert_eq!((snake.body[0], snake.body.len(), snake.score, snake.food), ((14, 6), 4, 1, (0, 0)));
    }

    #[test]
    fn walls_are_doors() {
        let mut snake = Snake::new();
        snake.turn((0, 1));
        for _ in 0..6 {
            assert!(snake.step(|_| 0));
        }
        assert_eq!(snake.body[0], (6, 0));
    }

    #[test]
    fn cannot_turn_back_but_can_bite_itself() {
        let mut snake = Snake::new();
        snake.turn((-1, 0));
        assert!(snake.step(|_| 0));
        assert_eq!(snake.body[0], (7, 6));
        snake.food = (8, 6);
        assert!(snake.step(|_| 0));
        snake.food = (9, 6);
        assert!(snake.step(|_| 0));
        for way in [(0, 1), (-1, 0)] {
            snake.turn(way);
            assert!(snake.step(|_| 0));
        }
        snake.turn((0, -1));
        assert!(!snake.step(|_| 0));
    }
}
