//! Fonts loaded for one print job only, so a page's metafile can draw text
//! in the document's own fonts (`pdfcer_emf::EmfText::EmbeddedFonts`).
//!
//! `AddFontMemResourceEx` makes a font visible to this process alone: no
//! file is written, nothing is installed, no registry key is touched, and
//! other programs never see it. [`PrivateFonts`] releases every font it
//! loaded when dropped, so hold it until the job has ended (`EndDoc`):
//! the spooler reads the fonts while the job is recorded. GDI embeds a
//! non-installed font in the spool file it records, which is how the
//! driver receives it.

use std::collections::BTreeSet;

/// Fonts loaded into this process for the life of the value.
#[derive(Debug, Default)]
pub struct PrivateFonts {
    #[cfg(windows)]
    handles: Vec<windows::Win32::Foundation::HANDLE>,
    loaded: BTreeSet<String>,
}

impl PrivateFonts {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Load `data` (an sfnt) under `name`, once per name: a second call
    /// with a name already loaded does nothing. Returns whether the font
    /// is loaded. Always `false` off Windows.
    pub fn load(&mut self, name: &str, data: &[u8]) -> bool {
        if self.loaded.contains(name) {
            return true;
        }
        if !self.add(data) {
            return false;
        }
        self.loaded.insert(name.to_owned());
        true
    }

    /// How many distinct fonts are loaded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.loaded.len()
    }

    /// Whether no font is loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.loaded.is_empty()
    }

    #[cfg(windows)]
    fn add(&mut self, data: &[u8]) -> bool {
        use windows::Win32::Graphics::Gdi::AddFontMemResourceEx;
        let Ok(size) = u32::try_from(data.len()) else {
            return false;
        };
        let mut count = 0u32;
        // SAFETY: `data` is valid for `size` bytes for the call; GDI copies
        // it. `count` outlives the call.
        let handle =
            unsafe { AddFontMemResourceEx(data.as_ptr().cast(), size, None, &raw mut count) };
        if handle.is_invalid() || count == 0 {
            return false;
        }
        self.handles.push(handle);
        true
    }

    #[cfg(not(windows))]
    #[allow(clippy::unused_self)] // the Windows twin records the handle
    fn add(&mut self, _data: &[u8]) -> bool {
        false
    }
}

#[cfg(windows)]
impl Drop for PrivateFonts {
    fn drop(&mut self) {
        use windows::Win32::Graphics::Gdi::RemoveFontMemResourceEx;
        for handle in self.handles.drain(..) {
            // SAFETY: each handle came from `AddFontMemResourceEx` and is
            // removed exactly once.
            let _ = unsafe { RemoveFontMemResourceEx(handle) };
        }
    }
}

/// The font families installed on this machine, as GDI names them; fonts
/// loaded with [`PrivateFonts`] are never listed. Empty off Windows.
#[must_use]
pub fn installed_font_families() -> BTreeSet<String> {
    #[cfg(windows)]
    {
        families_windows()
    }
    #[cfg(not(windows))]
    {
        BTreeSet::new()
    }
}

#[cfg(windows)]
fn families_windows() -> BTreeSet<String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::{
        DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
    };

    unsafe extern "system" fn each(
        font: *const LOGFONTW,
        _: *const TEXTMETRICW,
        _: u32,
        out: LPARAM,
    ) -> i32 {
        // SAFETY: GDI passes a valid LOGFONTW; `out` is the set passed
        // below, alive and exclusively borrowed for the enumeration.
        let (font, out) = unsafe { (&*font, &mut *(out.0 as *mut BTreeSet<String>)) };
        let len = font.lfFaceName.iter().position(|&u| u == 0).unwrap_or(32);
        let name = String::from_utf16_lossy(font.lfFaceName.get(..len).unwrap_or_default());
        // `@Face` is the vertical-writing twin of `Face`.
        if !name.starts_with('@') {
            out.insert(name);
        }
        1
    }

    let mut out = BTreeSet::new();
    let query = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..LOGFONTW::default()
    };
    // SAFETY: the screen DC is released below; `query` and `out` outlive
    // the enumeration, which is synchronous.
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return out;
        }
        EnumFontFamiliesExW(
            dc,
            &raw const query,
            Some(each),
            LPARAM(&raw mut out as isize),
            0,
        );
        ReleaseDC(None, dc);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn an_unloadable_font_is_refused_and_nothing_is_recorded() {
        let mut fonts = PrivateFonts::new();
        assert!(!fonts.load("pdfcer-0000000000000000", b"not a font"));
        assert!(fonts.is_empty());
    }

    /// The face GDI's mapper picks for `name`: `name` itself only when a
    /// font of that name is visible to this process.
    #[cfg(windows)]
    fn mapped_face(name: &str) -> String {
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateFontIndirectW, DEFAULT_CHARSET, DeleteDC, DeleteObject,
            GetTextFaceW, LOGFONTW, SelectObject,
        };
        let mut lf = LOGFONTW {
            lfCharSet: DEFAULT_CHARSET,
            ..LOGFONTW::default()
        };
        for (d, s) in lf.lfFaceName.iter_mut().zip(name.encode_utf16()) {
            *d = s;
        }
        let mut buf = [0u16; 32];
        // SAFETY: every GDI object made here is deleted before return.
        let n = unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontIndirectW(&raw const lf);
            let old = SelectObject(dc, font.into());
            let n = GetTextFaceW(dc, Some(&mut buf));
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
            n
        };
        let len = usize::try_from(n).unwrap_or(0).saturating_sub(1);
        String::from_utf16_lossy(buf.get(..len).unwrap_or_default())
    }

    /// GDI smoke: a rebuilt synthetic font loads privately, GDI's mapper
    /// then resolves its face name, and dropping the set releases it.
    /// (Memory fonts are never enumerable, so this asks the mapper.)
    #[cfg(windows)]
    #[test]
    fn a_font_loads_privately_and_is_released_on_drop() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/text/subset-donor.ttf"
        );
        let name = "pdfcer-print-face-smoke";
        let gids = (0..4).collect();
        let face = pdfcer_render::writer_seam::print_face(
            &std::fs::read(path).expect("fixture"),
            &gids,
            &std::collections::BTreeMap::new(),
            name,
        )
        .expect("rebuilds");
        assert_ne!(mapped_face(name), name, "not installed");
        {
            let mut fonts = PrivateFonts::new();
            assert!(fonts.load(name, &face.data), "AddFontMemResourceEx");
            assert!(fonts.load(name, &face.data), "second load is a no-op");
            assert_eq!(fonts.len(), 1);
            assert_eq!(
                mapped_face(name),
                name,
                "visible in-process: {}",
                mapped_face(name)
            );
        }
        assert_ne!(mapped_face(name), name, "released");
    }
}
