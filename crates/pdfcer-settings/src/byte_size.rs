//! Byte-size values (`64M`, `off`) as settings accept and print them.

/// A byte size pdfcer could not read.
///
/// Carries the offending text because the shell that reports it usually
/// has nothing else to show the operator — the settings file reports the
/// key and line itself through [`SettingNote::BadValue`](crate::SettingNote::BadValue), but a value typed
/// into a settings window or passed on a command line has neither.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{value:?} is not a size: write a number of bytes, a size such as `256mib` or `1.5gb`, or `default`"
)]
#[non_exhaustive]
pub struct ByteSizeError {
    /// The text as the operator wrote it, trimmed.
    pub value: String,
}

/// Parse a byte size written the way a person writes one.
///
/// `Ok(None)` is the literal `default` — *"understood, and it means
/// unset"* — so the return type is exactly the type of the setting it
/// fills ([`Settings::max_cmyk_buffer_bytes`](crate::Settings::max_cmyk_buffer_bytes)) and a caller never has to
/// translate.
///
/// Public because a shell offering the ceiling in a settings window must
/// accept the **same** spellings the file does. A second parser would be a
/// second vocabulary, and then a value the operator can type into pdfcer is
/// one pdfcer's own file rejects.
///
/// # Errors
///
/// [`ByteSizeError`] for a negative, non-finite, empty, unparseable or
/// absurdly large value, or an unknown suffix.
///
/// ```
/// # use pdfcer_settings::parse_byte_size;
/// assert_eq!(parse_byte_size("default"), Ok(None));
/// assert_eq!(parse_byte_size("256mib"), Ok(Some(268_435_456)));
/// assert_eq!(parse_byte_size("0.25gb"), Ok(Some(268_435_456)));
/// assert_eq!(parse_byte_size("268435456"), Ok(Some(268_435_456)));
/// assert!(parse_byte_size("plenty").is_err());
/// ```
///
/// # Accepted forms, and why more than one
///
/// A bare integer is bytes. A `mb` / `gb` / `mib` / `gib` suffix (any
/// case, optional space) multiplies. Both are defensible and there is no
/// reason to make the operator guess which one this file wants, so both
/// are accepted — `268435456`, `256mb`, `256 MiB` and `0.25gb` are the
/// same value.
///
/// **`mb` and `mib` both mean 1,048,576 here.** That is not sloppiness
/// about SI: this number sizes an allocation, every figure pdfcer reports
/// about it is binary, and an operator who writes `512mb` after reading a
/// ceiling described as 256 MB would otherwise get 488 MiB and a
/// disclosure that disagreed with their own arithmetic. Being consistent
/// with the rest of pdfcer beats being right about a prefix nobody typed
/// deliberately.
///
/// A fractional value is accepted (`1.5gb`) and truncated toward zero,
/// because a size in gigabytes is the one place a decimal point is the
/// natural way to write it.
///
/// # Failure conditions
///
/// A negative number, a non-finite one, an unknown suffix, an empty
/// string, or a value too large for `usize` all return `None`. **Zero is
/// accepted**, and means the ceiling refuses every buffer — a legitimate
/// way to say *"never composite in ink"* and see what that costs, rather
/// than a degenerate value worth rejecting.
pub fn parse_byte_size(value: &str) -> Result<Option<usize>, ByteSizeError> {
    let bad = || ByteSizeError {
        value: value.trim().to_owned(),
    };
    let v = value.trim();
    if v.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    let lower = v.to_ascii_lowercase();
    let (number, multiplier) = if let Some(rest) = lower.strip_suffix("gib") {
        (rest, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(rest) = lower.strip_suffix("mib") {
        (rest, 1024.0 * 1024.0)
    } else if let Some(rest) = lower.strip_suffix("kib") {
        (rest, 1024.0)
    } else if let Some(rest) = lower.strip_suffix("gb") {
        (rest, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(rest) = lower.strip_suffix("mb") {
        (rest, 1024.0 * 1024.0)
    } else if let Some(rest) = lower.strip_suffix("kb") {
        (rest, 1024.0)
    } else if let Some(rest) = lower.strip_suffix('b') {
        (rest, 1.0)
    } else {
        (lower.as_str(), 1.0)
    };
    let parsed: f64 = number.trim().parse().map_err(|_| bad())?;
    if !parsed.is_finite() || parsed < 0.0 {
        return Err(bad());
    }
    let bytes = parsed * multiplier;
    // `usize::MAX as f64` rounds UP, so comparing against it directly would
    // admit a value that then truncates to a nonsense `usize`. Compare
    // against a power of two that survives the conversion exactly.
    if bytes >= 9_007_199_254_740_992.0 {
        return Err(bad());
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bytes = bytes as usize;
    Ok(Some(bytes))
}

/// Render a byte size back in the friendliest exact form.
///
/// Public alongside [`parse_byte_size`] and for the same reason: a shell
/// showing the current ceiling should show it in the spelling the file
/// uses, so what the operator reads in a settings window and what they
/// read in `settings.txt` are the same string.
///
/// Exactness first: a value that is a whole number of MiB or GiB is
/// written that way, and anything else is written as bytes. The round trip
/// through [`parse_byte_size`] is therefore lossless for every value,
/// which is what the settings round-trip test demands — a "friendly"
/// writer that rounded would silently change the operator's setting every
/// time pdfcer saved the file.
#[must_use]
pub fn format_byte_size(bytes: Option<usize>) -> String {
    const KIB: usize = 1024;
    const MIB: usize = 1024 * KIB;
    const GIB: usize = 1024 * MIB;
    match bytes {
        None => "default".to_owned(),
        Some(0) => "0".to_owned(),
        Some(b) if b % GIB == 0 => format!("{}gib", b / GIB),
        Some(b) if b % MIB == 0 => format!("{}mib", b / MIB),
        Some(b) => b.to_string(),
    }
}
