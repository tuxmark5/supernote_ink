//! The pen, straight from its input device: about 480 positions per second.

use std::{
    fs::File,
    io::{Error, ErrorKind, Read, Result},
    os::fd::AsRawFd,
    time::Duration,
};

use libc::{CLOCK_MONOTONIC, POLLIN, pollfd, timespec};

use crate::{HEIGHT, WIDTH};

/**************************************************************************************************/

const NAME: &[u8] = b"Wacom-pen";

/// How many input devices to look at; the Nomad has 8.
const DEVICES: u32 = 16;

/// `EVIOCGNAME` with room for 80 bytes.
const GET_NAME: u32 = 0x8050_4506;

/// `EVIOCSCLOCKID`, which only concerns whoever asks.
const SET_CLOCK: u32 = 0x4004_45a0;

/// `EVIOCGABS` for the first axis; those of the others follow.
const GET_AXIS: u32 = 0x8018_4540;

/// The size of `input_event` on 64-bit systems.
const EVENT: usize = 24;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const SYN_REPORT: u16 = 0;
const BTN_TOOL_RUBBER: u16 = 0x141;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_PRESSURE: u16 = 0x18;

/// One more than the highest positions of the pen.
const PEN_WIDTH: i32 = 15820;
const PEN_HEIGHT: i32 = 11865;

const MAX_PRESSURE: f32 = 4095.0;

/**************************************************************************************************/

/// Where the pen is, touching the screen or above it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// In pixels of the panel.
    pub x: i32,
    pub y: i32,

    /// From 0 to 1.
    pub pressure: f32,

    pub is_touching: bool,
    pub is_eraser: bool,

    /// When the kernel got it; compare to `now`.
    pub time: Duration,
}

/**************************************************************************************************/

pub struct Pen {
    file: File,
    decoder: Decoder,
}

impl Pen {
    pub fn open() -> Result<Self> {
        let mut problem = Error::new(ErrorKind::NotFound, "found no pen");

        // The plugin host lets plugins open these, but not list the folder.
        for number in 0..DEVICES {
            let path = format!("/dev/input/event{number}");

            let file = match File::open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,

                Err(error) => {
                    problem = Error::new(error.kind(), format!("{path}: {error}"));
                    continue;
                }
            };

            let mut name = [0u8; 80];
            unsafe { libc::ioctl(file.as_raw_fd(), GET_NAME as _, name.as_mut_ptr()) };

            if !name.starts_with(NAME) {
                continue;
            }

            if unsafe { libc::ioctl(file.as_raw_fd(), SET_CLOCK as _, &CLOCK_MONOTONIC) } < 0 {
                return Err(Error::last_os_error());
            }

            let axis = |code| axis(&file, code);
            let decoder = Decoder::new(axis(ABS_X), axis(ABS_Y), axis(ABS_PRESSURE));
            return Ok(Self { file, decoder });
        }

        Err(problem)
    }

    /// Adds what the pen did, waiting for something at most as long as `timeout`.
    pub fn read(&mut self, timeout: Duration, out: &mut Vec<Sample>) -> Result<()> {
        let fd = self.file.as_raw_fd();
        let mut poll = pollfd { fd, events: POLLIN, revents: 0 };
        let timeout = timeout.as_millis().try_into().unwrap_or(i32::MAX);

        match unsafe { libc::poll(&raw mut poll, 1, timeout) } {
            0 => return Ok(()),
            1.. => {}

            _ => {
                let error = Error::last_os_error();
                let is_harmless = error.kind() == ErrorKind::Interrupted;
                return if is_harmless { Ok(()) } else { Err(error) };
            }
        }

        let mut buffer = [0; EVENT * 64];
        let length = self.file.read(&mut buffer)?;
        let (events, _) = buffer[..length].as_chunks::<EVENT>();
        out.extend(events.iter().filter_map(|event| self.decoder.push(event)));

        Ok(())
    }
}

/**************************************************************************************************/

/// What the kernel has for an axis, or 0 if it does not tell.
fn axis(file: &File, code: u16) -> i32 {
    // `input_absinfo`, which starts with the value.
    let mut info = [0i32; 6];
    let request = GET_AXIS + u32::from(code);
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, info.as_mut_ptr()) };
    if result < 0 { 0 } else { info[0] }
}

/**************************************************************************************************/

/// Puts samples together: the kernel only tells what changed.
///
/// Goes by the pressure and not by `BTN_TOUCH`, which at times stays set after the pen was lifted:
/// then everything that it does above the screen would count as touching.
#[derive(Default)]
struct Decoder {
    x: i32,
    y: i32,
    pressure: i32,
    is_eraser: bool,

    /// The pen was down already at the start, so the rest of that stroke does not count.
    is_late: bool,
}

impl Decoder {
    /// Takes what the kernel has at the start, as it does not repeat that.
    fn new(x: i32, y: i32, pressure: i32) -> Self {
        Self {
            x,
            y,
            pressure,
            is_eraser: false,
            is_late: pressure > 0,
        }
    }

    fn push(&mut self, event: &[u8; EVENT]) -> Option<Sample> {
        let long = |at: usize| u64::from_ne_bytes(event[at..at + 8].try_into().unwrap());
        let short = |at: usize| u16::from_ne_bytes([event[at], event[at + 1]]);
        let value = i32::from_ne_bytes(event[20..].try_into().unwrap());

        match (short(16), short(18)) {
            (EV_ABS, ABS_X) => self.x = value,
            (EV_ABS, ABS_Y) => self.y = value,
            (EV_ABS, ABS_PRESSURE) => self.pressure = value,
            (EV_KEY, BTN_TOOL_RUBBER) => self.is_eraser = value != 0,

            (EV_SYN, SYN_REPORT) => {
                self.is_late &= self.pressure > 0;

                return Some(Sample {
                    x: (self.x * WIDTH / PEN_WIDTH).clamp(0, WIDTH - 1),
                    y: (self.y * HEIGHT / PEN_HEIGHT).clamp(0, HEIGHT - 1),
                    pressure: (self.pressure as f32 / MAX_PRESSURE).clamp(0.0, 1.0),
                    is_touching: self.pressure > 0 && !self.is_late,
                    is_eraser: self.is_eraser,
                    time: Duration::from_secs(long(0)) + Duration::from_micros(long(8)),
                });
            }

            _ => {}
        }

        None
    }
}

/**************************************************************************************************/

/// By the clock of `Sample::time`.
pub fn now() -> Duration {
    let mut time = timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(CLOCK_MONOTONIC, &raw mut time) };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

/**************************************************************************************************/

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> [u8; EVENT] {
        let mut event = [0; EVENT];
        event[..8].copy_from_slice(&7u64.to_ne_bytes());
        event[8..16].copy_from_slice(&250_000u64.to_ne_bytes());
        event[16..18].copy_from_slice(&kind.to_ne_bytes());
        event[18..20].copy_from_slice(&code.to_ne_bytes());
        event[20..].copy_from_slice(&value.to_ne_bytes());
        event
    }

    #[test]
    fn keeps_what_did_not_change() {
        let mut decoder = Decoder::default();
        assert_eq!(decoder.push(&event(EV_ABS, ABS_X, 7910)), None);
        assert_eq!(decoder.push(&event(EV_ABS, ABS_Y, 11864)), None);
        assert_eq!(decoder.push(&event(EV_ABS, ABS_PRESSURE, 1)), None);
        let first = decoder.push(&event(EV_SYN, SYN_REPORT, 0)).unwrap();
        assert_eq!((first.x, first.y), (936, HEIGHT - 1));
        assert_eq!(first.time, Duration::from_millis(7250));
        assert!(first.is_touching && !first.is_eraser);

        decoder.push(&event(EV_ABS, ABS_PRESSURE, 4095));
        let second = decoder.push(&event(EV_SYN, SYN_REPORT, 0)).unwrap();
        assert_eq!(second, Sample { pressure: 1.0, ..first });
    }

    #[test]
    fn ignores_a_stuck_touch_button() {
        const BTN_TOUCH: u16 = 0x14a;

        let mut decoder = Decoder::default();
        decoder.push(&event(EV_KEY, BTN_TOUCH, 1));

        for (pressure, is_touching) in [(0, false), (900, true), (0, false)] {
            decoder.push(&event(EV_ABS, ABS_PRESSURE, pressure));
            let sample = decoder.push(&event(EV_SYN, SYN_REPORT, 0)).unwrap();
            assert_eq!(sample.is_touching, is_touching);
        }
    }

    #[test]
    fn skips_the_stroke_it_starts_in() {
        let mut decoder = Decoder::new(10, 10, 500);

        for (pressure, is_touching) in [(600, false), (0, false), (700, true)] {
            decoder.push(&event(EV_ABS, ABS_PRESSURE, pressure));
            let sample = decoder.push(&event(EV_SYN, SYN_REPORT, 0)).unwrap();
            assert_eq!(sample.is_touching, is_touching);
        }
    }

    #[test]
    fn stays_inside_the_panel() {
        let mut decoder = Decoder::default();
        decoder.push(&event(EV_ABS, ABS_X, 16000));
        decoder.push(&event(EV_ABS, ABS_Y, -3));
        let sample = decoder.push(&event(EV_SYN, SYN_REPORT, 0)).unwrap();
        assert_eq!((sample.x, sample.y), (WIDTH - 1, 0));
    }
}

/**************************************************************************************************/
