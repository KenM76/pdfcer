//! Display text for `EditError` variants whose wording depends on their fields.

/// The message for `EditError::ExtensionGapOutOfRange`. When `reach` is not
/// positive there is no valid gap at all (the dimension line sits within the
/// overshoot of the picked point), so the message says that instead of
/// stating an empty range.
pub(crate) fn extension_gap_message(id: u32, gap: f64, reach: f64) -> String {
    if reach > 0.0 {
        format!(
            "extension gap {gap} on ce dimension {id} is out of range: it must be at least 0 and less than {reach}, or the extension line would not be drawn"
        )
    } else {
        format!(
            "extension gap {gap} on ce dimension {id} cannot be set at that end: the dimension line is too close to the picked point for any gap to leave an extension line"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::extension_gap_message;

    #[test]
    fn positive_reach_states_the_range() {
        let m = extension_gap_message(4, 9.0, 6.5);
        assert!(m.contains("at least 0 and less than 6.5"), "{m}");
    }

    #[test]
    fn non_positive_reach_never_states_an_empty_range() {
        for reach in [0.0, -3.0] {
            let m = extension_gap_message(4, 0.5, reach);
            assert!(!m.contains("less than"), "{m}");
            assert!(m.contains("too close to the picked point"), "{m}");
        }
    }
}
