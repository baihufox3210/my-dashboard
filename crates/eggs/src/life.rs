//! Conway's Game of Life. The first generation is what is on the screen: every block of the
//! page falls apart into cells.

use crate::effects::{canvas, colours, screen, things};
use baihu_dom::{Ext, after, body, every, random};
use std::cell::RefCell;

const SIZE: f64 = 11.0;

pub struct Life {
    columns: usize,
    rows: usize,
    cells: Vec<bool>,
}

impl Life {
    pub fn new(columns: usize, rows: usize) -> Self {
        Self { columns, rows, cells: vec![false; columns * rows] }
    }

    pub fn set(&mut self, column: usize, row: usize) {
        if column < self.columns && row < self.rows {
            self.cells[row * self.columns + column] = true;
        }
    }

    pub fn alive(&self) -> impl Iterator<Item = (usize, usize)> {
        self.cells.iter().enumerate().filter(|(_, alive)| **alive).map(|(at, _)| (at % self.columns, at / self.columns))
    }

    /// The edges are joined, so nothing ever leaves.
    pub fn step(&mut self) {
        let (columns, rows) = (self.columns, self.rows);
        let next = (0..self.cells.len()).map(|at| {
            let (x, y) = (at % columns, at / columns);
            let mut around = 0;
            for row in [y + rows - 1, y, y + 1] {
                for column in [x + columns - 1, x, x + 1] {
                    around += usize::from(self.cells[row % rows * columns + column % columns]);
                }
            }
            // `around` counts the cell itself as well.
            around == 3 || (around == 4 && self.cells[at])
        });
        self.cells = next.collect();
    }
}

thread_local! {
    static CLOCK: RefCell<Option<baihu_dom::Timer>> = const { RefCell::new(None) };
}

pub fn play() {
    let (width, height) = screen();
    let Some((canvas, pen)) = canvas(width, height) else { return };
    let mut life = Life::new((width / SIZE).ceil() as usize, (height / SIZE).ceil() as usize);
    for thing in things() {
        let place = thing.get_bounding_client_rect();
        let cells = |from: f64, to: f64| (from.max(0.0) / SIZE) as usize..=(to.max(0.0) / SIZE) as usize;
        for row in cells(place.top(), place.bottom()) {
            for column in cells(place.left(), place.right()) {
                if random(100) < 34 {
                    life.set(column, row);
                }
            }
        }
    }
    let colours = colours();
    canvas.set_class_name("egg life");
    let mut draw = move || {
        pen.set_fill_style_str(&colours.sky);
        pen.fill_rect(0.0, 0.0, width, height);
        pen.set_fill_style_str(&colours.ink);
        for (column, row) in life.alive() {
            pen.fill_rect(column as f64 * SIZE + 1.0, row as f64 * SIZE + 1.0, SIZE - 2.0, SIZE - 2.0);
        }
        life.step();
    };
    draw();
    body().add(&canvas);
    CLOCK.set(Some(every(110, draw)));
    after(9_000, move || {
        canvas.class("gone", true);
        after(700, move || {
            CLOCK.set(None);
            canvas.remove();
        })
        .forever();
    })
    .forever();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(life: &Life) -> Vec<(usize, usize)> {
        life.alive().collect()
    }

    #[test]
    fn a_blinker_blinks() {
        let mut life = Life::new(6, 6);
        for column in 1..4 {
            life.set(column, 2);
        }
        let before = shape(&life);
        life.step();
        assert_eq!(shape(&life), [(2, 1), (2, 2), (2, 3)]);
        life.step();
        assert_eq!(shape(&life), before);
    }

    #[test]
    fn a_glider_comes_back_around_the_edge() {
        let mut life = Life::new(8, 8);
        for (column, row) in [(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)] {
            life.set(column, row);
        }
        let before = shape(&life);
        for _ in 0..32 {
            life.step();
        }
        assert_eq!(shape(&life), before);
        life.set(80, 80);
        assert_eq!(shape(&life), before);
    }
}
