//! Lume, the mascot of the welcome screen: a deep-sea anglerfish. The picture (`assets/lume-*.rgba`) is drawn with half
//! blocks, two pixels a cell. The loop has 40 ticks: the tail beats, the lure breathes and the eye blinks now and then.
use crate::text::{Seg, ink, seg};
use ratatui::style::Color;
use std::f64::consts::TAU;

struct Picture {
    width: usize,
    lure: (f64, f64),
    eye: (f64, f64),
    eye_radius: f64,
    rgba: &'static [u8],
}

/// The widest first.
const PICTURES: [Picture; 3] = [
    Picture {
        width: 44,
        lure: (39.56, 10.11),
        eye: (28.35, 19.89),
        eye_radius: 1.62,
        rgba: include_bytes!("../../assets/lume-44.rgba"),
    },
    Picture {
        width: 36,
        lure: (32.37, 8.19),
        eye: (23.19, 16.1),
        eye_radius: 1.33,
        rgba: include_bytes!("../../assets/lume-36.rgba"),
    },
    Picture {
        width: 24,
        lure: (21.58, 5.78),
        eye: (15.46, 11.37),
        eye_radius: 0.89,
        rgba: include_bytes!("../../assets/lume-24.rgba"),
    },
];

type Rgb = [f64; 3];
/// Covers the eye while it blinks.
const LID: Rgb = [43.0, 36.0, 51.0];
/// Where the fin meets the body, as a share of the width.
const TAIL_BASE: f64 = 0.2;

impl Picture {
    fn at(&self, x: f64, y: usize) -> Option<Rgb> {
        if x < 0.0 || x >= self.width as f64 {
            return None;
        }
        let p = self.rgba.get((y * self.width + x as usize) * 4..)?.get(..4)?;
        (p[3] > 0).then(|| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
    }

    /// Between two pixels, so that the fin slides instead of jumping.
    fn between(&self, x: f64, y: usize) -> Option<Rgb> {
        let (from, share) = (x.floor(), x - x.floor());
        match (self.at(from, y), self.at(from + 1.0, y)) {
            (Some(a), Some(b)) => Some([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share)),
            (None, b) => b.filter(|_| share > 0.5),
            (a, None) => a.filter(|_| share < 0.5),
        }
    }

    /// `swing` turns the fin (−1 to 1): seen from the side, it looks narrower as it turns, and darker when it goes away.
    fn pixel(&self, x: usize, y: usize, glow: f64, blink: bool, swing: f64) -> Option<Color> {
        let (at, base) = (x as f64, self.width as f64 * TAIL_BASE);
        let fin = at < base;
        let mut c = if fin {
            let scale = 1.0 - 0.3 * swing.abs();
            self.between(base - (base - at - 0.5) / scale - 0.5, y)?.map(|v| v * (1.0 - 0.12 * swing))
        } else {
            self.at(at, y)?
        };
        let from = |p: (f64, f64)| (at + 0.5 - p.0).hypot(y as f64 + 0.5 - p.1);
        let iris = c[0] > 90.0 && (c[0] > c[1] * 1.6 || c.iter().all(|v| *v > 170.0));
        let light = self.width as f64 * 0.11;
        if blink && iris && from(self.eye) < self.eye_radius {
            c = LID;
        } else if from(self.lure) < light {
            let k = 1.0 + (glow - 0.8) * 1.4 * (1.0 - from(self.lure) / light);
            c = c.map(|v| v * k);
        }
        let [r, g, b] = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
        Some(Color::Rgb(r, g, b))
    }
}

/// The widest picture that fits in `max` columns.
pub fn lume(tick: usize, max: usize) -> Vec<Vec<Seg>> {
    let k = tick % 40;
    let blink = matches!(k, 12 | 13 | 31);
    let turn = k as f64 / 40.0 * TAU;
    let glow = 0.6 + 0.1 * ((0.5 + 0.5 * turn.cos()) * 4.0).round();
    let swing = (turn * 2.0).sin();
    let picture = PICTURES.iter().find(|p| p.width <= max).unwrap_or(&PICTURES[PICTURES.len() - 1]);
    let line = |y: usize| {
        let mut segs: Vec<Seg> = vec![];
        for x in 0..picture.width {
            let half = |y: usize| picture.pixel(x, y, glow, blink, swing);
            let cell = match (half(y), half(y + 1)) {
                (Some(top), below) => ink("▀", top).bg(below),
                (None, Some(below)) => ink("▄", below),
                (None, None) => seg(" "),
            };
            match segs.last_mut() {
                Some(last) if (last.fg, last.bg) == (cell.fg, cell.bg) => last.text.push_str(&cell.text),
                _ => segs.push(cell),
            }
        }
        segs
    };
    (0..picture.rgba.len() / picture.width / 4).step_by(2).map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::width_of;

    #[test]
    fn fits_moves_and_loops() {
        assert_eq!(lume(0, 100).len(), 21);
        assert!(lume(3, 30).iter().all(|r| width_of(r) == 24));
        assert_ne!(lume(0, 100), lume(5, 100));
        assert_eq!(lume(7, 100), lume(47, 100));
        for p in &PICTURES {
            assert_eq!(p.rgba.len() % (p.width * 8), 0);
        }
    }
}
