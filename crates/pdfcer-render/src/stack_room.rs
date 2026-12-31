//! How deep nested content may go: as deep as the calling thread's stack
//! allows, measured rather than counted.
//!
//! Form XObjects, Type 3 glyph procedures, soft-mask groups and tiling
//! patterns each run their content through a nested interpreter, so every
//! level of nesting is a few native stack frames. ISO 32000-2 Annex C sets
//! no nesting limit and PDF/A (ISO 19005-1 §6.1.12) requires a reader not to
//! impose one, so a legitimate chain may be any depth the reader can hold.
//! What a level costs is stack, and the stack is the evidence the guard reads:
//! before entering a level the renderer measures how far the stack has grown
//! since the render began and refuses the level when it would leave less than
//! [`STACK_RESERVE`] of the thread's stack. Cycles are refused separately, at
//! any depth.

use std::cell::Cell;

/// The stack size assumed for a thread that has not called
/// [`declare_thread_stack`]: 2 MiB, Rust's default for a spawned thread;
/// 1 MiB on `wasm32`, the default shadow stack of `wasm32-unknown-unknown`.
pub const ASSUMED_THREAD_STACK: usize = if cfg!(target_arch = "wasm32") {
    1 << 20
} else {
    2 << 20
};

/// Stack left free below the deepest nested level, for the leaf work a level
/// does (paths, glyphs, image and font decoding) and for what the caller used
/// before the render began.
pub(crate) const STACK_RESERVE: usize = 512 << 10;

thread_local! {
    static DECLARED: Cell<usize> = const { Cell::new(ASSUMED_THREAD_STACK) };
}

/// Tell the renderer the size, in bytes, of the calling thread's stack.
///
/// Renders on this thread then nest content as deep as that stack allows,
/// less a fixed reserve. A thread that never calls this is assumed to have
/// [`ASSUMED_THREAD_STACK`], so a render on a smaller stack (the Windows
/// main thread has 1 MiB) must declare it. Declaring more than the thread
/// has can overflow the stack on a deeply nested file; declaring less only
/// refuses nesting sooner. The `pdfcer` CLI and the parallel page workers declare their own
/// stacks.
///
/// # Examples
///
/// ```
/// let handle = std::thread::Builder::new()
///     .stack_size(64 << 20)
///     .spawn(|| pdfcer_render::declare_thread_stack(64 << 20))
///     .unwrap();
/// handle.join().unwrap();
/// ```
pub fn declare_thread_stack(bytes: usize) {
    DECLARED.with(|d| d.set(bytes));
}

/// The stack size [`declare_thread_stack`] last declared on this thread, or
/// [`ASSUMED_THREAD_STACK`].
#[must_use]
pub fn thread_stack() -> usize {
    DECLARED.with(Cell::get)
}

/// The address of a local in the caller's frame.
#[inline(always)]
pub(crate) fn stack_address() -> usize {
    let probe = 0u8;
    std::ptr::addr_of!(probe).addr()
}

/// Whether a stack that has grown `used` bytes since the render began has
/// room for another nested level on this thread.
pub(crate) fn has_room(used: usize) -> bool {
    used.saturating_add(STACK_RESERVE) <= thread_stack()
}
