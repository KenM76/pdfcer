//! Machine facts and OS services pdfcer's shells need and its engine must
//! never touch: the image-decode memory budget, the OS clipboard
//! ([`clipboard`]), the system font folders ([`system_font_folders`]) and
//! the faces for non-embedded Chinese, Japanese and Korean fonts
//! ([`cjk_fonts`]).
//!
//! The engine is reproducible from its inputs and compiles for `wasm32`, so
//! it never asks how much memory the machine has (decision 227). A shell
//! calls [`decode_limits`] once and hands the result to the renderer
//! (`RenderOptions::with_decode_limits` in `pdfcer-render`).
//!
//! The budget, in order of precedence:
//!
//! 1. the operator's figure (`--max-image-memory`, the `max_image_memory`
//!    setting), [`BudgetSource::Operator`];
//! 2. half the machine's physical memory, capped by a Linux cgroup limit,
//!    [`BudgetSource::PhysicalMemory`];
//! 3. [`DecodeLimits::FALLBACK_MEMORY_BUDGET`] where memory cannot be read,
//!    [`BudgetSource::Fallback`].
//!
//! # Example
//!
//! ```
//! use pdfcer_host::{BudgetSource, resolve_decode_limits};
//!
//! let derived = resolve_decode_limits(None, Some(1_000_000), Some(16 << 30));
//! assert_eq!(derived.limits.memory_budget, 8 << 30);
//! assert_eq!(derived.limits.max_pixels, Some(1_000_000));
//! assert_eq!(derived.source, BudgetSource::PhysicalMemory);
//! ```

// Not `forbid`: reading physical memory on Windows and macOS is one FFI
// call each, allowed where it is made (tools/check-engine-lint-policy.py).
#![deny(unsafe_code)]
// Panic-free: it parses /proc and cgroup files.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod cjk_fonts;
pub mod clipboard;
mod font_folders;
mod memory;

pub use font_folders::{home_dir, system_font_folders};
pub use memory::{parse_cgroup_limit, parse_meminfo_total, physical_memory_bytes};
pub use pdfcer_image_codec::peak::DecodeLimits;

/// Where [`DerivedLimits::limits`]'s memory budget came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BudgetSource {
    /// The operator supplied the figure.
    Operator,
    /// Half the machine's physical memory.
    PhysicalMemory,
    /// The machine's memory could not be read; the library fallback.
    Fallback,
}

impl BudgetSource {
    /// A short phrase for a status line: `set by the operator`, `half of
    /// physical memory` or `fallback, memory unreadable`.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Operator => "set by the operator",
            Self::PhysicalMemory => "half of physical memory",
            Self::Fallback => "fallback, memory unreadable",
        }
    }
}

/// The limits a shell hands the renderer, with how they were derived so
/// the shell can disclose them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DerivedLimits {
    /// The budget and pixel cap.
    pub limits: DecodeLimits,
    /// Where the budget came from.
    pub source: BudgetSource,
    /// The physical memory consulted, when it was read.
    pub physical_bytes: Option<u64>,
}

/// The limits from the operator's figures and a known physical memory
/// size, without querying the machine: what [`decode_limits`] does after
/// reading the memory, and what tests call.
///
/// `memory` and `max_pixels` are the operator's figures, `None` when not
/// set; `physical` is the machine's memory, `None` when unreadable.
#[must_use]
pub fn resolve_decode_limits(
    memory: Option<u64>,
    max_pixels: Option<u64>,
    physical: Option<u64>,
) -> DerivedLimits {
    let (limits, source) = match (memory, physical) {
        (Some(bytes), _) => (DecodeLimits::new(bytes), BudgetSource::Operator),
        (None, Some(phys)) => (
            DecodeLimits::for_physical_memory(phys),
            BudgetSource::PhysicalMemory,
        ),
        (None, None) => (DecodeLimits::default(), BudgetSource::Fallback),
    };
    DerivedLimits {
        limits: limits.with_max_pixels(max_pixels),
        source,
        physical_bytes: physical,
    }
}

/// [`resolve_decode_limits`] over this machine's [`physical_memory_bytes`],
/// read only when the operator gave no figure.
#[must_use]
pub fn decode_limits(memory: Option<u64>, max_pixels: Option<u64>) -> DerivedLimits {
    let physical = if memory.is_some() {
        None
    } else {
        physical_memory_bytes()
    };
    resolve_decode_limits(memory, max_pixels, physical)
}

/// The limits with no operator figures: half this machine's physical
/// memory, or the library fallback, and no pixel cap.
#[must_use]
pub fn default_decode_limits() -> DecodeLimits {
    decode_limits(None, None).limits
}
