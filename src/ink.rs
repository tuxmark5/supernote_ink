use std::{io::Result, sync::Arc};

use crate::{Brush, Dot, Layer, Rect, Refresher, Sample, brush::join};

/**************************************************************************************************/

/// Draws strokes. Takes its own ink out again when dropped.
pub struct Ink {
    pub brush: Brush,

    layer: Arc<Layer>,
    refresher: Refresher,
    drawn: Vec<(i32, i32)>,

    /// The end of the stroke, while the pen is down.
    last: Option<Dot>,
}

/**************************************************************************************************/

impl Ink {
    pub fn open() -> Result<Self> {
        let layer = Arc::new(Layer::open()?);

        Ok(Self {
            brush: Brush::default(),
            refresher: Refresher::new(layer.clone()),
            layer,
            drawn: Vec::new(),
            last: None,
        })
    }

    /// Takes the ink out again. Returns how many pixels were left, as others empty the layer too.
    pub fn clear(&mut self) -> usize {
        let mut area = None;
        let mut count = 0;

        for &(x, y) in &self.drawn {
            count += usize::from(self.layer.erase(x, y));
            area = join(area, Rect::new(x, y, x, y));
        }

        let drawn = std::mem::take(&mut self.drawn);

        if let Some(area) = area {
            self.refresher.push(area, drawn);
        }

        count
    }

    pub fn draw(&mut self, samples: &[Sample]) {
        let mut area = None;

        for sample in samples {
            if !sample.is_touching || sample.is_eraser {
                self.last = None;
                continue;
            }

            let width = self.brush.width(sample.pressure);
            let dot = Dot { x: sample.x, y: sample.y, width };

            if self.last == Some(dot) {
                continue;
            }

            let changed = self.last.unwrap_or(dot).draw_to(dot, |x, y| {
                if self.layer.fill(x, y) {
                    self.drawn.push((x, y));
                }
            });

            area = join(area, changed);
            self.last = Some(dot);
        }

        if let Some(area) = area {
            self.refresher.push(area, []);
        }
    }

    /// How many requests to refresh the driver has refused.
    pub fn failures(&self) -> usize { self.refresher.failures() }
}

impl Drop for Ink {
    fn drop(&mut self) { self.clear(); }
}

/**************************************************************************************************/
