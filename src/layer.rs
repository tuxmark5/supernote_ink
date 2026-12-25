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

/// Of a layer, one byte for each pixel.
const SIZE: usize = (WIDTH * HEIGHT) as usize;

/// The page, the ink and one more that looks like the page.
const LAYERS: usize = 3;

const GET_INFO: u32 = 0x4854_5201;
const DISPLAY_AREA: u32 = 0x4854_5701;

/// The mode that the tablet itself uses for handwriting, `EINK_SHOW_MODE_CURSOR`.
const INK_MODE: i32 = 8;

/// Goes with the mode, in the byte after it.
const INK_FLAGS: i32 = 1;

/**************************************************************************************************/

/// Lies above the page. The note app empties it now and then, so nothing stays for good.
pub struct Layer {
    file: File,
    layers: *mut u8,
}

/**************************************************************************************************/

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

    /// Makes a pixel black. Returns whether it was empty before.
    pub fn fill(&self, x: i32, y: i32) -> bool { self.replace(x, y, EMPTY, BLACK) }

    /// Empties a pixel. Returns whether it was black before.
    pub fn empty(&self, x: i32, y: i32) -> bool { self.replace(x, y, BLACK, EMPTY) }

    /// Shows what changed in an area.
    pub fn refresh(&self, area: Rect) -> Result<()> {
        // The driver writes into the request: sending one twice has crashed the kernel.
        let mut request = new_request(area);
        let fd = self.file.as_raw_fd();

        // It returns positive numbers at times, which are not errors.
        if unsafe { libc::ioctl(fd, DISPLAY_AREA as _, request.as_mut_ptr()) } < 0 {
            return Err(Error::last_os_error());
        }

        Ok(())
    }

    fn replace(&self, x: i32, y: i32, from: u8, to: u8) -> bool {
        if !(0..WIDTH).contains(&x) || !(0..HEIGHT).contains(&y) {
            return false;
        }

        // The ink comes after the page.
        let pixel = unsafe { self.layers.add(SIZE + (y * WIDTH + x) as usize) };
        let is_from = unsafe { pixel.read_volatile() } == from;

        if is_from {
            unsafe { pixel.write_volatile(to) };
        }

        is_from
    }
}

impl Drop for Layer {
    fn drop(&mut self) { unsafe { libc::munmap(self.layers.cast::<c_void>(), SIZE * LAYERS) }; }
}

/**************************************************************************************************/

/// An area, the offset of the layer and the mode; the rest is spare room, as the size is a guess.
fn new_request(area: Rect) -> [i32; 16] {
    let [left, top, right, bottom] = area.grown(2).sides();
    let mut request = [0; 16];
    request[..4].copy_from_slice(&[left, top, right, bottom]);
    request[4] = SIZE as i32;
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
