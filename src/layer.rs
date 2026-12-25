//! The ink layer of `/dev/ebc`. Everything that the driver gets goes through here.

use std::{
    fs::{File, OpenOptions},
    io::{Error, Result},
    os::fd::AsRawFd,
    ptr,
};

use libc::{MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE, c_void};

use crate::{HEIGHT, Rect, WIDTH};

/**************************************************************************************************/

const BLACK: u8 = 0;
const EMPTY: u8 = 0x90;
const WHITE: u8 = 0xff;

/// Of a layer, one byte for each pixel.
const SIZE: usize = (WIDTH * HEIGHT) as usize;

/// The page, the ink and what the driver takes the panel to show.
const LAYERS: usize = 3;

const PAGE: usize = 0;
const INK: usize = 1;
const PANEL: usize = 2;

/// Almost black, to tell marks from what apps draw.
const COVER: u8 = 1;

const GET_INFO: u32 = 0x4854_5201;
const DISPLAY_AREA: u32 = 0x4854_5701;

/// The mode that the tablet itself uses for handwriting, `EINK_SHOW_MODE_CURSOR`.
const INK_MODE: i32 = 8;

/// Goes with the mode, in the byte after it.
const INK_FLAGS: i32 = 1;

/**************************************************************************************************/

/// Lies above the page. The note app empties it soon after the pen has moved away.
pub struct Layer {
    file: File,
    layers: *mut u8,
}

// Pixels are only accessed as volatile bytes, which other processes change at any time anyway.
unsafe impl Send for Layer {}
unsafe impl Sync for Layer {}

/**************************************************************************************************/

impl Layer {
    pub fn open() -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/ebc")?;

        // The driver fills in 24 bytes, but nothing says that it always will.
        let mut info = [0u32; 256];

        if unsafe { libc::ioctl(file.as_raw_fd(), GET_INFO as _, info.as_mut_ptr()) } < 0 {
            return Err(Error::last_os_error());
        }

        if info[1] != (HEIGHT as u32) << 16 | WIDTH as u32 || info[3] as usize != SIZE {
            return Err(Error::other(format!("unknown display: {:x?}", &info[..6])));
        }

        let access = PROT_READ | PROT_WRITE;
        let fd = file.as_raw_fd();

        let layers =
            unsafe { libc::mmap(ptr::null_mut(), SIZE * LAYERS, access, MAP_SHARED, fd, 0) };

        if layers == MAP_FAILED {
            return Err(Error::last_os_error());
        }

        Ok(Self { file, layers: layers.cast() })
    }

    /// Darkens a light pixel of the page itself, so that ink there stays visible when another
    /// program empties the ink. Returns what to give to `uncover` later, or `None` if the page is
    /// dark there anyway.
    pub fn cover(&self, x: i32, y: i32) -> Option<u8> {
        let old = self.light(x, y)?;
        self.write(PAGE, x, y, if Self::is_mark(x, y) { COVER } else { 0 });
        Some(old)
    }

    /// Lets the page through again, unless there is new ink.
    pub fn empty(&self, x: i32, y: i32) {
        if !self.is_black(x, y) {
            self.write(INK, x, y, EMPTY);
        }
    }

    /// Makes a pixel look like the page. Returns whether it was black. It has to be refreshed and
    /// then emptied, which `Refresher` does: the driver does not repaint pixels that are just
    /// empty.
    pub fn erase(&self, x: i32, y: i32) -> bool {
        let Some(page) = self.read(PAGE, x, y) else { return false };
        let is_black = self.is_black(x, y);
        self.erase_to(x, y, page);
        is_black
    }

    /// The same if it is known what the page has.
    pub fn erase_to(&self, x: i32, y: i32, page: u8) {
        // The page has 4 bits per pixel, the ink 8. Black ones look right already.
        let gray = page & 0xf;
        self.write(INK, x, y, if gray == 0 { EMPTY } else { gray * 0x11 });
    }

    /// Makes a pixel black. Returns whether it was not before.
    pub fn fill(&self, x: i32, y: i32) -> bool {
        let is_new = self.read(INK, x, y).is_some_and(|value| value != BLACK);

        if is_new {
            self.write(INK, x, y, BLACK);
        }

        is_new
    }

    /// Whether a pixel of the ink is anything but empty.
    pub fn has_ink(&self, x: i32, y: i32) -> bool {
        self.read(INK, x, y).is_none_or(|value| value != EMPTY)
    }

    pub fn is_black(&self, x: i32, y: i32) -> bool { self.read(INK, x, y) == Some(BLACK) }

    /// Whether `cover` was the last to change a pixel, which has to be a mark.
    pub fn is_covered(&self, x: i32, y: i32) -> bool { self.read(PAGE, x, y) == Some(COVER) }

    /// Whether `is_covered` can tell about a pixel. Only few, as going from black to almost black
    /// and back might be visible.
    pub fn is_mark(x: i32, y: i32) -> bool { (x + 3 * y).rem_euclid(8) == 0 }

    pub fn is_page_dark(&self, x: i32, y: i32) -> bool {
        self.read(PAGE, x, y).is_some_and(is_dark)
    }

    /// Whether the panel shows ink. That may also be true where the page is dark. Screenshots do
    /// not have the ink.
    pub fn is_shown(&self, x: i32, y: i32) -> bool { self.read(PANEL, x, y).is_some_and(is_dark) }

    /// What the page has there, for `uncover`, or `None` if it is dark.
    pub fn light(&self, x: i32, y: i32) -> Option<u8> {
        self.read(PAGE, x, y).filter(|&value| !is_dark(value))
    }

    /// The page in an area, row by row. Much faster than pixel by pixel, as the memory is not
    /// cached.
    pub fn page(&self, area: Rect) -> Vec<u8> {
        let [left, top, right, bottom] = area.sides();
        let width = (right - left + 1) as usize;
        let mut page = vec![0; width * (bottom - top + 1) as usize];

        for (row, y) in page.chunks_exact_mut(width).zip(top..) {
            if let Some(start) = self.pixel(PAGE, left, y) {
                unsafe { ptr::copy_nonoverlapping(start, row.as_mut_ptr(), width) };
            }
        }

        page
    }

    /// Makes a pixel of the ink black, or white whatever the page has there. Does not look at it,
    /// which would take most of the time.
    pub fn paint(&self, x: i32, y: i32, is_black: bool) {
        self.write(INK, x, y, if is_black { BLACK } else { WHITE });
    }

    /// The same for the page itself, where black marks are recognized by `is_covered`.
    pub fn paint_page(&self, x: i32, y: i32, is_black: bool) {
        let black = if Self::is_mark(x, y) { COVER } else { 0 };
        self.write(PAGE, x, y, if is_black { black } else { WHITE & 0xf });
    }

    /// Gives a pixel of the page a value that it had before.
    pub fn restore_page(&self, x: i32, y: i32, old: u8) { self.write(PAGE, x, y, old); }

    /// Has the next refresh repaint a pixel of the ink, even if the driver takes the panel to show
    /// it already. That is wrong when it was interrupted, see CLAUDE.md. Nothing else is visible in
    /// between.
    pub fn redo(&self, x: i32, y: i32) {
        if let Some(ink) = self.read(INK, x, y) {
            self.write(PANEL, x, y, if ink < 0x80 { 0xf } else { 0 });
        }
    }

    /// Shows what changed in an area.
    pub fn refresh(&self, area: Rect) -> Result<()> {
        // The driver writes into the request: sending one twice has crashed the kernel.
        let mut request = new_request(area);
        let fd = self.file.as_raw_fd();

        // 17 seems to mean that there was nothing to repaint.
        if unsafe { libc::ioctl(fd, DISPLAY_AREA as _, request.as_mut_ptr()) } < 0 {
            return Err(Error::last_os_error());
        }

        Ok(())
    }

    /// Undoes `cover`, unless the page is light again. It may also be black since: the display
    /// merges ink into the page at times.
    pub fn uncover(&self, x: i32, y: i32, old: u8) {
        if self.is_page_dark(x, y) {
            self.write(PAGE, x, y, old);
        }
    }

    fn pixel(&self, layer: usize, x: i32, y: i32) -> Option<*mut u8> {
        let is_inside = (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y);

        is_inside.then(|| unsafe { self.layers.add(SIZE * layer + (y * WIDTH + x) as usize) })
    }

    fn read(&self, layer: usize, x: i32, y: i32) -> Option<u8> {
        self.pixel(layer, x, y).map(|pixel| unsafe { pixel.read_volatile() })
    }

    /// Does nothing outside of the panel.
    fn write(&self, layer: usize, x: i32, y: i32, value: u8) {
        if let Some(pixel) = self.pixel(layer, x, y) {
            unsafe { pixel.write_volatile(value) };
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) { unsafe { libc::munmap(self.layers.cast::<c_void>(), SIZE * LAYERS) }; }
}

/**************************************************************************************************/

/// Whether a pixel of the page or panel is, which have 4 bits.
fn is_dark(value: u8) -> bool { value & 0xf < 8 }

/// An area, the offset of the layer and the mode; the rest is spare room, as the size is a guess.
fn new_request(area: Rect) -> [i32; 16] {
    let [left, top, right, bottom] = area.grown(2).sides();
    let mut request = [0; 16];
    request[..4].copy_from_slice(&[left, top, right, bottom]);
    request[4] = (SIZE * INK) as i32;
    request[5] = INK_FLAGS << 8 | INK_MODE;
    request
}

/**************************************************************************************************/

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_what_the_tablet_does() {
        let request = new_request(Rect::new(0, 100, 50, HEIGHT - 1).unwrap());
        assert_eq!(request[..6], [0, 98, 52, HEIGHT - 1, 2_628_288, 0x0108]);
        assert_eq!(request[6..], [0; 10]);
    }
}

/**************************************************************************************************/
