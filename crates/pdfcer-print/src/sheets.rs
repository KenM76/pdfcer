//! The standard sheet sizes pdfcer knows by name: ISO 216 A and B, ANSI
//! (ASME Y14.1) and ARCH. One table, read by [`crate::service`] and by
//! `compose::parse_sheet_size`, so a name means the same sheet everywhere.

/// A sheet's size in the unit its standard defines it in.
#[derive(Clone, Copy)]
enum Dim {
    /// ISO 216, millimetres.
    Mm(u16, u16),
    /// ANSI and ARCH, inches.
    In(f64, f64),
}

/// One standard sheet, portrait.
#[derive(Clone, Copy)]
pub(crate) struct StandardSheet {
    /// The form id: Windows' `DMPAPER_*` value where Windows defines this
    /// exact sheet, otherwise one at or above [`SERVICE_LOCAL_IDS`].
    pub(crate) id: u16,
    /// The operator-facing name, e.g. `"A4"`, `"ARCH D"`.
    pub(crate) name: &'static str,
    dim: Dim,
}

/// The first form id that is pdfcer's own rather than a `DMPAPER_*` value.
pub(crate) const SERVICE_LOCAL_IDS: u16 = 0x8000;

const fn local(n: u16) -> u16 {
    SERVICE_LOCAL_IDS + n
}

const fn mm(id: u16, name: &'static str, w: u16, h: u16) -> StandardSheet {
    StandardSheet {
        id,
        name,
        dim: Dim::Mm(w, h),
    }
}

const fn inch(id: u16, name: &'static str, w: f64, h: f64) -> StandardSheet {
    StandardSheet {
        id,
        name,
        dim: Dim::In(w, h),
    }
}

/// Every standard sheet, in the order a paper list shows them.
pub(crate) const STANDARD_SHEETS: &[StandardSheet] = &[
    inch(1, "Letter", 8.5, 11.0),
    inch(5, "Legal", 8.5, 14.0),
    inch(3, "Tabloid", 11.0, 17.0),
    inch(24, "ANSI C", 17.0, 22.0),
    inch(25, "ANSI D", 22.0, 34.0),
    inch(26, "ANSI E", 34.0, 44.0),
    mm(local(0), "A0", 841, 1189),
    mm(local(1), "A1", 594, 841),
    mm(66, "A2", 420, 594),
    mm(8, "A3", 297, 420),
    mm(9, "A4", 210, 297),
    mm(11, "A5", 148, 210),
    mm(70, "A6", 105, 148),
    mm(local(2), "B0", 1000, 1414),
    mm(local(3), "B1", 707, 1000),
    mm(local(4), "B2", 500, 707),
    mm(local(5), "B3", 353, 500),
    mm(42, "B4", 250, 353),
    mm(local(6), "B5", 176, 250),
    mm(local(7), "B6", 125, 176),
    inch(local(8), "ARCH A", 9.0, 12.0),
    inch(local(9), "ARCH B", 12.0, 18.0),
    inch(local(10), "ARCH C", 18.0, 24.0),
    inch(local(11), "ARCH D", 24.0, 36.0),
    inch(local(12), "ARCH E", 36.0, 48.0),
    inch(local(13), "ARCH E1", 30.0, 42.0),
];

impl StandardSheet {
    /// The sheet in points, portrait. Metric sheets are rounded to 0.01 pt
    /// so the same name always gives the same numbers.
    pub(crate) fn size_pt(&self) -> (f64, f64) {
        match self.dim {
            Dim::Mm(w, h) => {
                let pt = |v: u16| (f64::from(v) * 7200.0 / 25.4).round() / 100.0;
                (pt(w), pt(h))
            }
            Dim::In(w, h) => (w * 72.0, h * 72.0),
        }
    }
}

/// The sheet with this form id.
pub(crate) fn by_id(id: u16) -> Option<&'static StandardSheet> {
    STANDARD_SHEETS.iter().find(|s| s.id == id)
}

/// The sheet with this name, ignoring case, spaces, `-` and `_`
/// (`"arch-d"` and `"ARCH D"` are the same sheet).
#[cfg(any(feature = "compose", test))]
pub(crate) fn by_name(name: &str) -> Option<&'static StandardSheet> {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_'))
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let want = key(name);
    STANDARD_SHEETS.iter().find(|s| key(s.name) == want)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    #[test]
    fn ids_and_names_are_unique() {
        for (i, a) in STANDARD_SHEETS.iter().enumerate() {
            assert!(by_name(a.name).is_some_and(|s| s.id == a.id), "{}", a.name);
            for b in STANDARD_SHEETS.iter().skip(i + 1) {
                assert_ne!(a.id, b.id, "{} and {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn sizes_match_their_standards() {
        assert_eq!(by_name("a4").unwrap().size_pt(), (595.28, 841.89));
        assert_eq!(by_name("letter").unwrap().size_pt(), (612.0, 792.0));
        assert_eq!(by_name("arch-d").unwrap().size_pt(), (1728.0, 2592.0));
        assert_eq!(by_id(42).unwrap().size_pt(), (708.66, 1000.63));
        assert!(by_name("A7").is_none());
    }
}
