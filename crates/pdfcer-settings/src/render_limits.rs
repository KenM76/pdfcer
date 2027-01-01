//! The render-limit settings (decision 246): one key per
//! `pdfcer_render::RenderLimits` field, plus `render_limits = on|off`, the
//! one switch that lifts them all.
//!
//! This crate does not depend on the renderer, so it carries the names and
//! the values; `pdfcer_render::RenderLimits::resolve` turns them into the
//! limits a run renders under, for every shell. The renderer's tests pin
//! that [`RENDER_LIMIT_KEYS`] and `RenderLimits::NAMES` agree.

use super::{SettingNote, format_byte_size, parse_byte_size};
use std::fmt::Write as _;

/// The render-limit keys, in file order. Each is also a CLI flag with `_`
/// spelled `-` (`max_ps_steps` is `--max-ps-steps`).
pub const RENDER_LIMIT_KEYS: [&str; 10] = [
    "max_ps_steps",
    "max_function_work",
    "max_mesh_records",
    "max_mesh_triangles",
    "max_nested_paints",
    "max_page_content",
    "max_coverage",
    "max_tile_cell_bytes",
    "max_tile_copies",
    "max_nested_work",
];

/// What each key's number counts, written into the settings file.
const MEANINGS: [&str; 10] = [
    "operators one type 4 (PostScript) function may run per evaluation",
    "function evaluations one type 1 shading may spend before it is sampled coarser",
    "vertices or patches read from one mesh shading",
    "triangles one mesh shading is drawn with",
    "content streams one page may run nested inside patterns, groups and forms",
    "bytes of decoded content one page may hold at once",
    "times the page's area one page may paint, in total",
    "bytes one tiling-pattern cell may raster to",
    "copies of a tiling cell's /BBox per step",
    "work one page may spend inside patterns, groups and forms: a unit per content byte, 4096 per stream",
];

/// The keys whose value is a byte size (`256mib`) rather than a count.
fn is_bytes(key: &str) -> bool {
    matches!(key, "max_page_content" | "max_tile_cell_bytes")
}

/// One render limit's setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum LimitSetting {
    /// pdfcer's built-in value (written `default`).
    #[default]
    Default,
    /// No limit (written `unlimited`; `off` and `none` are read too).
    Unlimited,
    /// This many: steps, evaluations, records, triangles, paints, copies,
    /// times the page area, or bytes, as the key says.
    At(u64),
}

/// A render-limit value pdfcer could not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{value:?} is not a limit: write `default`, `unlimited`, or a whole number (a byte size such as `512mib` for a byte limit)"
)]
#[non_exhaustive]
pub struct LimitSettingError {
    /// The text as the operator wrote it, trimmed.
    pub value: String,
}

/// Parse one render limit for `key`: `default`, `unlimited` (or `off`,
/// `none`), or a number — a whole count with optional `_` or `,`
/// separators, or for a byte key any spelling [`parse_byte_size`] reads.
/// Zero is accepted and means "none at all".
///
/// Public so a shell's `--max-*` flags accept exactly what the settings
/// file does.
///
/// # Errors
///
/// [`LimitSettingError`] for anything else.
///
/// ```
/// # use pdfcer_settings::{LimitSetting, parse_limit_setting};
/// assert_eq!(parse_limit_setting("max_ps_steps", "5_000_000"), Ok(LimitSetting::At(5_000_000)));
/// assert_eq!(parse_limit_setting("max_page_content", "1gib"), Ok(LimitSetting::At(1 << 30)));
/// assert_eq!(parse_limit_setting("max_coverage", "unlimited"), Ok(LimitSetting::Unlimited));
/// assert!(parse_limit_setting("max_coverage", "lots").is_err());
/// ```
pub fn parse_limit_setting(key: &str, value: &str) -> Result<LimitSetting, LimitSettingError> {
    let v = value.trim();
    let bad = || LimitSettingError {
        value: v.to_owned(),
    };
    match v.to_ascii_lowercase().as_str() {
        "default" => return Ok(LimitSetting::Default),
        "unlimited" | "off" | "none" => return Ok(LimitSetting::Unlimited),
        _ => {}
    }
    if is_bytes(key) {
        let bytes = parse_byte_size(v).map_err(|_| bad())?.ok_or_else(bad)?;
        return Ok(LimitSetting::At(u64::try_from(bytes).unwrap_or(u64::MAX)));
    }
    let digits: String = v.chars().filter(|c| !matches!(c, '_' | ',')).collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    digits.parse().map(LimitSetting::At).map_err(|_| bad())
}

/// [`parse_limit_setting`]'s inverse.
#[must_use]
pub fn format_limit_setting(key: &str, setting: LimitSetting) -> String {
    match setting {
        LimitSetting::Default => "default".to_owned(),
        LimitSetting::Unlimited => "unlimited".to_owned(),
        LimitSetting::At(n) if is_bytes(key) => format_byte_size(usize::try_from(n).ok()),
        LimitSetting::At(n) => n.to_string(),
    }
}

/// The saved render limits: the off switch and one [`LimitSetting`] per
/// [`RENDER_LIMIT_KEYS`] entry. The default is every limit at pdfcer's
/// built-in value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct RenderLimitSettings {
    /// `render_limits = off`: every render limit is lifted, and a number
    /// set for one key still caps that one. Depth and cycle guards are
    /// not render limits and stay on.
    pub off: bool,
    values: [LimitSetting; 10],
}

impl RenderLimitSettings {
    /// The setting for `key`, or `None` when `key` is not a render limit.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<LimitSetting> {
        self.iter().find(|(k, _)| *k == key).map(|(_, s)| s)
    }

    /// Set `key`'s limit; `false` (and nothing changed) when `key` is not a
    /// render limit.
    pub fn set(&mut self, key: &str, setting: LimitSetting) -> bool {
        let slot = RENDER_LIMIT_KEYS
            .iter()
            .zip(self.values.iter_mut())
            .find(|(k, _)| **k == key);
        slot.map(|(_, v)| *v = setting).is_some()
    }

    /// Every key with its setting, in [`RENDER_LIMIT_KEYS`] order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, LimitSetting)> + '_ {
        RENDER_LIMIT_KEYS
            .iter()
            .copied()
            .zip(self.values.iter().copied())
    }

    /// Whether `key` is `render_limits` or one of [`RENDER_LIMIT_KEYS`].
    pub(crate) fn owns(key: &str) -> bool {
        key == "render_limits" || RENDER_LIMIT_KEYS.contains(&key)
    }

    /// Apply one of this group's keys from the settings file.
    pub(crate) fn apply(&mut self, key: &str, value: &str, line: usize) -> Option<SettingNote> {
        let bad = |using: &str| SettingNote::BadValue {
            key: key.to_owned(),
            value: value.to_owned(),
            line,
            using: using.to_owned(),
        };
        if key == "render_limits" {
            match value.trim() {
                "on" => self.off = false,
                "off" => self.off = true,
                _ => return Some(bad("on")),
            }
            return None;
        }
        match parse_limit_setting(key, value) {
            Ok(setting) => {
                self.set(key, setting);
                None
            }
            Err(_) => Some(bad("default")),
        }
    }

    /// This group's block of the settings file.
    pub(crate) fn write(&self, out: &mut String) {
        out.push_str(
            "# Render limits: how much work one page may take before pdfcer stops\n\
             # drawing part of it and says which limit it reached. They guard\n\
             # against files built to hang or exhaust a reader; raise one when a\n\
             # real page is cut short. Depth and loop guards are not among them.\n\
             #   on = the limits below apply (the default)\n\
             #   off = lift every limit below; a number set below still applies\n",
        );
        let _ = writeln!(
            out,
            "render_limits = {}\n",
            if self.off { "off" } else { "on" }
        );
        out.push_str("# Each: default, unlimited, or a number (bytes for the byte limits).\n");
        for ((key, setting), meaning) in self.iter().zip(MEANINGS) {
            let _ = writeln!(out, "# {meaning}");
            let _ = writeln!(out, "{key} = {}", format_limit_setting(key, setting));
        }
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip_through_their_spelling() {
        for key in RENDER_LIMIT_KEYS {
            for s in [
                LimitSetting::Default,
                LimitSetting::Unlimited,
                LimitSetting::At(0),
            ] {
                assert_eq!(
                    parse_limit_setting(key, &format_limit_setting(key, s)),
                    Ok(s)
                );
            }
            let big = LimitSetting::At(3 << 20);
            assert_eq!(
                parse_limit_setting(key, &format_limit_setting(key, big)),
                Ok(big)
            );
        }
        assert!(
            parse_limit_setting("max_ps_steps", "1mib").is_err(),
            "a count is not a size"
        );
    }

    #[test]
    fn an_unknown_key_is_refused_and_changes_nothing() {
        let mut s = RenderLimitSettings::default();
        assert!(!s.set("max_everything", LimitSetting::Unlimited));
        assert_eq!(s, RenderLimitSettings::default());
        assert_eq!(s.get("max_everything"), None);
    }
}
