//! Draws what the pen of a Supernote Nomad does straight into the ink layer of its display.

/**************************************************************************************************/

mod brush;
mod ink;
mod layer;
mod pen;
mod picture;
mod rect;
mod refresher;

/**************************************************************************************************/

pub use crate::{
    brush::{Brush, Dot},
    ink::Ink,
    layer::Layer,
    pen::{Pen, Sample, now},
    picture::{Image, Picture, Pixel},
    rect::{HEIGHT, Rect, WIDTH},
    refresher::Refresher,
};

/**************************************************************************************************/
