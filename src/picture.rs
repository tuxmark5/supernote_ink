use std::{io::Result, sync::Arc, time::Duration};

use crate::{Layer, Rect, Refresher, now};

/**************************************************************************************************/

/// How long after the ink was emptied the panel stops. What is sent again too early stops as well.
const STOP_TIME: Duration = Duration::from_millis(15);

/// How many pixels of each shade to look at.
const PROBES: usize = 24;

/**************************************************************************************************/

/// Of the panel, black or white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixel {
    pub x: i32,
    pub y: i32,
    pub is_black: bool,
}

/**************************************************************************************************/

/// What `Picture` shows. Takes some milliseconds to prepare.
#[derive(Debug, PartialEq)]
pub struct Image {
    area: Rect,
    pixels: Vec<Pixel>,

    /// Some of the pixels, and those black ones of them that the page can be recognized by.
    probes: Vec<Pixel>,
    marks: Vec<Pixel>,
}

impl Image {
    /// `None` if all of it is outside of the panel.
    pub fn new(pixels: Vec<Pixel>) -> Option<Self> {
        let places: Vec<_> = pixels.iter().map(|pixel| (pixel.x, pixel.y)).collect();
        let (black, white): (Vec<Pixel>, Vec<_>) = pixels.iter().partition(|pixel| pixel.is_black);
        let marks: Vec<_> = black.iter().filter(|p| Layer::is_mark(p.x, p.y)).copied().collect();

        Some(Self {
            area: Rect::around(&places)?,
            probes: spread(&black).chain(spread(&white)).collect(),
            marks: spread(&marks).collect(),
            pixels,
        })
    }
}

/**************************************************************************************************/

/// Something opaque in the ink, for the time until an app shows the same. Goes away when dropped.
pub struct Picture {
    layer: Arc<Layer>,
    refresher: Refresher,
    image: Arc<Image>,

    /// The pixels that the page had otherwise, and what it had there. The latest are at the end.
    covered: Vec<(Pixel, u8)>,

    /// When the ink was emptied, until that is dealt with.
    wiped: Option<Duration>,
}

impl Picture {
    /// Shows it at once.
    pub fn show(image: Arc<Image>) -> Result<Self> {
        let layer = Arc::new(Layer::open()?);

        let mut picture = Self {
            refresher: Refresher::new(layer.clone()),
            layer,
            image,
            covered: Vec::new(),
            wiped: None,
        };

        picture.paint();
        picture.cover();
        Ok(picture)
    }

    /// Whether an app has drawn the same on the page.
    pub fn is_on_page(&self) -> bool {
        let is_there =
            |p: &&Pixel| self.layer.is_page_dark(p.x, p.y) && !self.layer.is_covered(p.x, p.y);

        // Edges may differ a little.
        3 * self.image.marks.iter().filter(is_there).count() > 2 * self.image.marks.len()
    }

    /// Draws it again if another program emptied the ink. Has to be called every few milliseconds.
    /// Returns whether that is still being dealt with.
    pub fn repair(&mut self) -> bool {
        // White ink is no different from what a white page has there.
        let is_whole = self.image.probes.iter().all(|p| self.layer.has_ink(p.x, p.y));

        if !is_whole {
            self.paint();
            self.wiped = Some(now());
        } else if self.wiped.take_if(|at| now().saturating_sub(*at) >= STOP_TIME).is_some() {
            // Emptying the ink has stopped the panel, though the driver takes it for done.
            for (pixel, _) in &self.covered {
                self.layer.redo(pixel.x, pixel.y);
            }

            self.refresher.push(self.image.area, []);
        }

        // An app may also have drawn the page anew.
        let is_bare = |p: &Pixel| !self.layer.is_page_dark(p.x, p.y);

        if !self.is_on_page() && self.image.marks.iter().any(is_bare) {
            self.cover();
        }

        self.wiped.is_some()
    }

    fn paint(&self) {
        for pixel in &self.image.pixels {
            self.layer.paint(pixel.x, pixel.y, pixel.is_black);
        }

        self.refresher.push(self.image.area, []);
    }

    /// Draws it on the page as well, in case the display is repainted right after the ink was
    /// emptied.
    fn cover(&mut self) {
        let page = self.layer.page(self.image.area);

        for &pixel in &self.image.pixels {
            let Some(old) = self.image.area.index(pixel.x, pixel.y).map(|at| page[at]) else {
                continue;
            };

            if (old & 0xf < 8) != pixel.is_black {
                self.layer.paint_page(pixel.x, pixel.y, pixel.is_black);
                self.covered.push((pixel, old));
            }
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        if !self.is_on_page() {
            for &(pixel, old) in &self.covered {
                self.layer.restore_page(pixel.x, pixel.y, old);
            }
        }

        let page = self.layer.page(self.image.area);

        for pixel in &self.image.pixels {
            if let Some(at) = self.image.area.index(pixel.x, pixel.y) {
                self.layer.erase_to(pixel.x, pixel.y, page[at]);
            }
        }

        self.refresher.push(
            self.image.area,
            self.image.pixels.iter().map(|pixel| (pixel.x, pixel.y)),
        );
    }
}

/**************************************************************************************************/

/// Some of the pixels, from all over them.
fn spread(pixels: &[Pixel]) -> impl Iterator<Item = Pixel> {
    pixels.iter().copied().step_by((pixels.len() / PROBES).max(1))
}

/**************************************************************************************************/
