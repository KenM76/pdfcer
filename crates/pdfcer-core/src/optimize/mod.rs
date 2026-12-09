//! Optimize: operator-chosen size reduction (decision 191). The settings,
//! plan and encoders live in `pdfcer-optimize`, re-exported here whole; the
//! session verbs (`EditSession::plan_optimize`, `apply_optimize`,
//! `save_optimized`, `optimize_to_budget`) are in [`crate::edit`], and
//! [`lower_version`] opens a session, so it lives here too.

pub use crate::edit::lower_version::{
    LowerError, LowerOptions, LowerRoute, LoweredVersion, lower_version,
};
pub use pdfcer_optimize::*;

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod annots_tests;
#[cfg(test)]
mod brotli_tests;
#[cfg(test)]
mod cleanup_tests;
#[cfg(test)]
mod compat_tests;
#[cfg(test)]
#[path = "content/round_reach_tests.rs"]
mod content_round_reach_tests;
#[cfg(test)]
#[path = "content/round_tests.rs"]
mod content_round_tests;
#[cfg(test)]
#[path = "content/tests.rs"]
mod content_tests;
#[cfg(test)]
mod discard_tests;
#[cfg(test)]
mod flatten_layers_tests;
#[cfg(test)]
mod fragments_tests;
#[cfg(test)]
#[path = "image/budget_tests.rs"]
mod image_budget_tests;
#[cfg(test)]
#[path = "image/pipeline_auto_tests.rs"]
mod image_pipeline_auto_tests;
#[cfg(test)]
#[path = "image/pipeline_brotli_tests.rs"]
mod image_pipeline_brotli_tests;
#[cfg(test)]
#[path = "image/pipeline_cap_tests.rs"]
mod image_pipeline_cap_tests;
#[cfg(test)]
#[path = "image/pipeline_ccitt_tests.rs"]
mod image_pipeline_ccitt_tests;
#[cfg(test)]
#[path = "image/pipeline_convert_tests.rs"]
mod image_pipeline_convert_tests;
#[cfg(test)]
#[path = "image/pipeline_copies_tests.rs"]
mod image_pipeline_copies_tests;
#[cfg(test)]
#[path = "image/pipeline_jbig2_tests.rs"]
mod image_pipeline_jbig2_tests;
#[cfg(test)]
#[path = "image/pipeline_jpeg_tests.rs"]
mod image_pipeline_jpeg_tests;
#[cfg(test)]
#[path = "image/pipeline_keyed_tests.rs"]
mod image_pipeline_keyed_tests;
#[cfg(test)]
#[path = "image/pipeline_lzw_tests.rs"]
mod image_pipeline_lzw_tests;
#[cfg(test)]
#[path = "image/pipeline_matte_tests.rs"]
mod image_pipeline_matte_tests;
#[cfg(test)]
#[path = "image/pipeline_predict_tests.rs"]
mod image_pipeline_predict_tests;
#[cfg(test)]
#[path = "image/pipeline_runlength_tests.rs"]
mod image_pipeline_runlength_tests;
#[cfg(test)]
#[path = "image/pipeline_ssim_tests.rs"]
mod image_pipeline_ssim_tests;
#[cfg(test)]
#[path = "image/pipeline_tests.rs"]
mod image_pipeline_tests;
#[cfg(test)]
#[path = "image/pipeline_version_tests.rs"]
mod image_pipeline_version_tests;
#[cfg(test)]
#[path = "image/preset_tests.rs"]
mod image_preset_tests;
#[cfg(test)]
mod object_data_tests;
#[cfg(test)]
mod objects_tests;
#[cfg(test)]
mod search_index_tests;
#[cfg(test)]
mod smooth_tests;
#[cfg(test)]
mod struct_dest_tests;
#[cfg(test)]
pub(crate) mod tests;
