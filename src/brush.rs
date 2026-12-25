use crate::Rect;

/**************************************************************************************************/

/// How wide lines are, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub thin: f32,

    /// At full pressure. People rarely get past 0.4.
    pub thick: f32,
}

/**************************************************************************************************/

impl Brush {
    /// Grows quickly at first, as most of writing takes little pressure.
    pub fn width(self, pressure: f32) -> i32 {
        (self.thin + (self.thick - self.thin) * pressure.clamp(0.0, 1.0).sqrt()) as i32
    }
}

impl Default for Brush {
    fn default() -> Self { Self { thin: 3.0, thick: 8.0 } }
}

/**************************************************************************************************/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
}

/**************************************************************************************************/

impl Dot {
    /// Calls `draw` for each pixel, some of them outside the panel. Returns the area.
    pub fn draw(self, mut draw: impl FnMut(i32, i32)) -> Option<Rect> {
        let reach = self.width / 2;

        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if 4 * (dx * dx + dy * dy) <= self.width * self.width {
                    draw(self.x + dx, self.y + dy);
                }
            }
        }

        let (left, top) = (self.x - reach, self.y - reach);
        Rect::new(left, top, self.x + reach, self.y + reach)
    }

    /// A line from this dot to another, pixels coming up more than once.
    pub fn draw_to(self, end: Self, mut draw: impl FnMut(i32, i32)) -> Option<Rect> {
        let steps = (end.x - self.x).abs().max((end.y - self.y).abs()).max(1);
        let mut area = None;

        for step in 0..=steps {
            let between = |a: i32, b: i32| a + (b - a) * step / steps;

            let dot = Self {
                x: between(self.x, end.x),
                y: between(self.y, end.y),
                width: between(self.width, end.width),
            };

            area = join(area, dot.draw(&mut draw));
        }

        area
    }
}

/**************************************************************************************************/

pub(crate) fn join(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    a.into_iter().chain(b).reduce(Rect::join)
}

/**************************************************************************************************/

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn gets_wider_with_pressure() {
        let brush = Brush::default();
        assert_eq!([0.0, 0.25, 1.0, 9.0].map(|p| brush.width(p)), [3, 5, 8, 8]);
    }

    #[test]
    fn draws_lines_without_gaps_inside_the_area() {
        let start = Dot { x: 100, y: 100, width: 3 };

        for (x, y) in [(140, 107), (93, 160), (60, 60), (100, 100)] {
            let mut pixels = HashSet::new();
            let end = Dot { x, y, width: 7 };
            let area = start.draw_to(end, |x, y| _ = pixels.insert((x, y))).unwrap();
            let [left, top, right, bottom] = area.sides();
            assert!(pixels.contains(&(100, 100)) && pixels.contains(&(x, y)));

            assert!(
                pixels
                    .iter()
                    .all(|&(x, y)| { (left..=right).contains(&x) && (top..=bottom).contains(&y) })
            );

            let columns: HashSet<_> = pixels.iter().map(|p| p.0).collect();
            let rows: HashSet<_> = pixels.iter().map(|p| p.1).collect();
            assert_eq!(columns.len() as i32, right - left + 1);
            assert_eq!(rows.len() as i32, bottom - top + 1);
        }
    }

    #[test]
    fn has_no_area_outside_the_panel() {
        assert_eq!(Dot { x: -50, y: 5, width: 8 }.draw(|_, _| {}), None);
    }
}

/**************************************************************************************************/
