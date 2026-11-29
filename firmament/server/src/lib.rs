//! Stream 3D effects to mapped LEDs: read a positions file, compute each LED's color from where
//! it is, and send the frames to WLED over DDP.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

pub mod bridge;
pub mod catalog;
pub mod cone;
pub mod ddp;
pub mod effect;
pub mod error;
pub mod light;
pub mod live_effect;
pub mod mqtt;
pub mod outage;
pub mod positions;
#[cfg(feature = "preview")]
pub mod preview;
pub mod schedule;
pub mod script;
pub mod stream;
pub mod wled;

pub use error::Error;
