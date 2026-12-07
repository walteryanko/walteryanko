pub mod analysis;
pub mod audio;
pub mod dsp;
pub mod macros;
pub mod model;
pub mod plan;
pub mod project;
pub mod spectrum;
pub use model::*;
pub type Result<T> = std::result::Result<T, String>;

pub mod mastering;
pub mod loudness;
pub mod master_plan;
pub mod doctor;
pub mod master_export;
pub mod translation;
pub mod full_auto;
pub mod support;

pub mod master_analysis;
mod export_stream;

pub mod pcm_cache;
pub mod memory;

pub mod vocal;
pub mod music;
pub mod encoded_export;

pub mod stem_studio;

pub mod console;
