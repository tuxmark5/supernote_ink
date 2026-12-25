/// Of the panel, in pixels.
pub const HEIGHT: i32 = 1404;
pub const WIDTH: i32 = 1872;

/**************************************************************************************************/

/// Pixels of the panel, never empty nor outside of it: the driver trusts what it gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    /// What is inside the panel, if anything. All four sides are included.
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
        let rect = Self {
            left: left.max(0),
            top: top.max(0),
            right: right.min(WIDTH - 1),
            bottom: bottom.min(HEIGHT - 1),
        };

        (rect.left <= rect.right && rect.top <= rect.bottom).then_some(rect)
    }

    /// The smallest one with all these pixels, leaving out those outside of the panel.
    pub fn around<'a>(pixels: impl IntoIterator<Item = &'a (i32, i32)>) -> Option<Self> {
        pixels
            .into_iter()
            .filter_map(|&(x, y)| Self::new(x, y, x, y))
            .reduce(Self::join)
    }

    pub fn grown(self, by: u16) -> Self {
        let by = i32::from(by);

        Self {
            left: (self.left - by).max(0),
            top: (self.top - by).max(0),
            right: (self.right + by).min(WIDTH - 1),
            bottom: (self.bottom + by).min(HEIGHT - 1),
        }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// Which pixel of the area that is, row by row, if it is inside.
    pub fn index(self, x: i32, y: i32) -> Option<usize> {
        let is_inside =
            (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y);

        let width = self.right - self.left + 1;
        is_inside.then(|| ((y - self.top) * width + x - self.left) as usize)
    }

    /// Left, top, right and bottom.
    pub fn sides(self) -> [i32; 4] { [self.left, self.top, self.right, self.bottom] }
}

/**************************************************************************************************/

pub(crate) fn join(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    a.into_iter().chain(b).reduce(Rect::join)
}

/**************************************************************************************************/

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_the_panel() {
        let rect = Rect::new(i32::MIN, -5, i32::MAX, 9000).unwrap();
        assert_eq!(rect.sides(), [0, 0, WIDTH - 1, HEIGHT - 1]);
        assert_eq!(rect.grown(u16::MAX), rect);
    }

    #[test]
    fn is_never_empty() {
        assert_eq!(Rect::new(10, 10, 9, 20), None);
        assert_eq!(Rect::new(WIDTH, 0, WIDTH + 5, 5), None);
        assert_eq!(Rect::new(-9, 0, -1, 5), None);
        assert!(Rect::new(3, 3, 3, 3).is_some());
    }

    #[test]
    fn joins() {
        let a = Rect::new(1, 20, 3, 40).unwrap();
        let b = Rect::new(10, 2, 30, 4).unwrap();
        assert_eq!(a.join(b).sides(), [1, 2, 30, 40]);
    }

    #[test]
    fn counts_pixels_by_rows() {
        let rect = Rect::new(5, 7, 9, 8).unwrap();
        assert_eq!([rect.index(5, 7), rect.index(6, 8)], [Some(0), Some(6)]);
        assert_eq!([rect.index(10, 7), rect.index(5, 9)], [None, None]);
    }

    #[test]
    fn surrounds_pixels() {
        let around = Rect::around(&[(5, 40), (-1, 7), (9, 8)]).unwrap();
        assert_eq!(around.sides(), [5, 8, 9, 40]);
        assert_eq!(Rect::around(&[]), None);
    }
}

/**************************************************************************************************/
