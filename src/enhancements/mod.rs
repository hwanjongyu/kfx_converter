pub mod cover;
#[cfg(not(target_arch = "wasm32"))]
pub mod dictionary;
#[cfg(not(target_arch = "wasm32"))]
pub mod klld_extractor;
#[cfg(not(target_arch = "wasm32"))]
pub mod sdr;
#[cfg(not(target_arch = "wasm32"))]
pub mod word_wise;

pub use cover::{
    CoverError, CoverOptimizer, FALLBACK_PLACEHOLDER_JPEG, KINDLE_MAX_CONTENT_IMAGE_DIM,
    detect_image_format,
};
#[cfg(not(target_arch = "wasm32"))]
pub use dictionary::{DictionaryError, DictionarySource, LemmaDictionary, LoadedDictionary};
#[cfg(not(target_arch = "wasm32"))]
pub use klld_extractor::{extract_klld_entries, find_kindle_klld, import_klld_to_cache};
#[cfg(not(target_arch = "wasm32"))]
pub use sdr::SdrDeployer;
#[cfg(not(target_arch = "wasm32"))]
pub use word_wise::{WordWiseBuilder, WordWiseGloss, WordWisePacingConfig};
