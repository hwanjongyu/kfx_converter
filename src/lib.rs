//! # KFX Converter
//! High-performance native EPUB to Amazon KFX converter in Rust.

pub mod container;
pub mod css;
pub mod enhancements;
pub mod epub;
pub mod ion;
pub mod ir;
pub(crate) mod media;
pub mod packager;
#[cfg(not(target_arch = "wasm32"))]
pub mod pipeline;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod sdr_fs;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod storage;
pub mod symbols;
#[cfg(not(target_arch = "wasm32"))]
pub mod sync;
pub(crate) mod util;
pub mod validator;

pub use container::{ChunkEntry, ContainerError, ContainerHeader, KfxContainer, KfxEntity};
pub use enhancements::{CoverError, CoverOptimizer};
#[cfg(not(target_arch = "wasm32"))]
pub use enhancements::{WordWiseBuilder, WordWiseGloss, WordWisePacingConfig};
pub use epub::{EpubError, EpubReadOutcome, EpubReader};
pub use ion::{IonError, IonReader, IonValue, IonWriter, encode_varuint, wrap_enty_header};
pub use ir::{
    BlockStyle, BookIR, ContentType, DropCapStyle, FontSizeBucket, SpanStyles, TextAlignment,
    TextFormatFlags,
};
pub use packager::{KfxPackager, PackagerError};
#[cfg(not(target_arch = "wasm32"))]
pub use pipeline::{
    ConversionOptions, ConversionPipeline, ConversionReport, PipelineError, conversion_log_path,
};
pub use symbols::{KFX_SYMBOL_TABLE, KfxSymbol, symbol_id, symbol_name};
#[cfg(not(target_arch = "wasm32"))]
pub use sync::{KindleBookFile, KindleSync, SyncError};
pub use util::format_file_size;
#[cfg(not(target_arch = "wasm32"))]
pub use util::format_relative_time;
pub use validator::{KfxPreflightValidator, ValidationError, ValidationReport};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_symbols_lookup() {
        assert_eq!(symbol_name(1), Some("$ion"));
        assert_eq!(symbol_name(409), Some("bcContId"));
        assert_eq!(symbol_name(851), Some("vertex_list"));
        assert_eq!(symbol_name(9999), None);
    }

    #[test]
    fn test_container_roundtrip() {
        let entities = vec![
            KfxEntity {
                entity_id: 852,
                chunk_type: 409,
                data: b"MOCK_METADATA_CHUNK".to_vec(),
            },
            KfxEntity {
                entity_id: 853,
                chunk_type: 260,
                data: b"MOCK_STORYLINE_CHUNK".to_vec(),
            },
        ];

        let mut buffer = Cursor::new(Vec::new());
        let total_size = KfxContainer::write_to(&entities, "CR!MOCKCONTAINERID123", &mut buffer)
            .expect("Write failed");
        assert!(total_size > 0);

        let data = buffer.into_inner();
        assert_eq!(&data[0..4], b"CONT");
        assert_eq!(data.len(), total_size as usize);
    }
}
