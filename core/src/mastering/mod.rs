//! Deterministic stereo mastering. Project history owns `MasterState`; this
//! module owns only parameters, validation, and short-lived DSP memory.
pub mod dsp;
pub mod model;

pub use dsp::{MasterMeters, MasterProcessor};
pub use model::*;
