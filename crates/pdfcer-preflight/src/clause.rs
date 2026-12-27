//! Clause citations appended to conformance-check messages.

/// `message` with `(clause)` before its final full stop.
pub(crate) fn with_clause(message: &str, clause: &str) -> String {
    let body = message.strip_suffix('.').unwrap_or(message);
    format!("{body} ({clause}).")
}
