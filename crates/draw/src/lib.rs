//! Drawing. The vocabulary (painter, colours, springs, rectangles) comes from the `compose`, `shapes` and `motion` crates of
//! Smooth (MIT or Apache-2.0); the window it goes to is ours.
pub mod color;
pub mod geom;
pub mod gfx;
pub mod motion;
pub mod painter;

pub use color::{Color, Palette};
pub use geom::{rect, Rect};
pub use gfx::{Card, Gfx, Screen};
pub use painter::{Align, Bitmap, Painter, TextStyle};
