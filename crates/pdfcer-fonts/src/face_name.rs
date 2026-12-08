//! Font-name normalisation shared by the face matchers: the §9.6.4 subset
//! tag and a comparison key for family names.

/// `base_font` without a §9.6.4 subset tag (`ABCDEF+`).
#[must_use]
pub fn strip_subset_tag(base_font: &str) -> &str {
    match base_font.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => base_font,
    }
}

/// A family name reduced for comparison: ASCII alphanumerics, lowercased,
/// a trailing `PSMT`/`MT`/`PS` dropped (`TimesNewRomanPSMT` and
/// `Times New Roman` compare equal).
#[must_use]
pub fn family_key(name: &str) -> String {
    let key: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    ["psmt", "mt", "ps"]
        .iter()
        .find_map(|s| key.strip_suffix(s).filter(|k| !k.is_empty()))
        .map_or_else(|| key.clone(), str::to_owned)
}
