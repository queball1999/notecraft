//! NoteCraft L0: geometry, colors, units, ink stroke types, input normalization.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod geometry;
pub mod ink;
pub mod input;
pub mod shape;
pub mod touch;

pub use geometry::{Aabb, Vec2};
pub use ink::{simplify, InkColor, InkPoint, InkTexture, InkTool, Stroke};
pub use input::{PointerEvent, PointerKind, PointerPhase, PointerSample};
pub use shape::{Shape, ShapeKind};
pub use touch::{Fed, Gesture, GestureRecognizer, PalmGuard, TouchEvent, TouchInput, TouchRole};

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 0;
