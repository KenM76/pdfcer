//! Locks for external programs that the tests launch and that cannot run as
//! two instances at once.

use std::sync::{Mutex, MutexGuard};

static DRAWING_PROGRAM: Mutex<()> = Mutex::new(());

/// Serialises a drawing program launches: a second concurrent instance dies on
/// a drawing program's single-instance D-Bus registration (`Gio::DBus::Error`). All
/// of this crate's integration tests share one process; cargo runs this
/// binary and `pdfcer-render`'s one after the other, never together.
pub fn drawing_program_lock() -> MutexGuard<'static, ()> {
    DRAWING_PROGRAM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
