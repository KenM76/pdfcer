//! The /DA string a creation writes and the appearance it is drawn with.

use super::author_kernel::*;
use super::author_spec::*;
use super::button_look::std14_resource_key;
use super::{FieldRefusal, FormEditError, appearance::resolve_dr_fonts};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::vartext::{FontResource, TextColor};
use pdfcer_session::session::SessionCore;

/// The `/DR /Font` key `app`'s `/DA` names; refused with
/// [`FieldRefusal::FieldFontNotInResources`] when a
/// [`FieldFont::Resource`] is not in `/DR /Font`. A standard face cannot
/// fail: the caller adds its resource.
pub fn field_da_key(core: &SessionCore, app: &FieldAppearance) -> Result<Vec<u8>, FormEditError> {
    match &app.font {
        FieldFont::Standard(f) => Ok(std14_resource_key(*f).to_vec()),
        FieldFont::Resource(name) => {
            let present: Vec<String> = acroform_dr_font_keys(core)
                .iter()
                .map(|k| String::from_utf8_lossy(k).into_owned())
                .collect();
            if present.iter().any(|k| k.as_bytes() == name.as_slice()) {
                return Ok(name.clone());
            }
            Err(FormEditError::Authoring(
                FieldRefusal::FieldFontNotInResources {
                    name: String::from_utf8_lossy(name).into_owned(),
                    available: if present.is_empty() {
                        "none -- the AcroForm has no /DR /Font dictionary".to_owned()
                    } else {
                        present.join(", ")
                    },
                },
            ))
        }
    }
}

/// The `/DA` for a new text or choice field: `None` is the creation
/// default, Helvetica at auto size in black, byte-identical to what the
/// verbs wrote before they took an appearance.
pub fn creation_da(
    core: &SessionCore,
    app: Option<&FieldAppearance>,
) -> Result<CreationDa, FormEditError> {
    let Some(app) = app else {
        return Ok(CreationDa {
            da: pdfcer_fonts::vartext::default_appearance_string(
                b"Helv",
                0.0,
                TextColor::Gray(0.0),
            ),
            resources: vec![FontResource {
                name: b"Helv".to_vec(),
                font: Std14::Helvetica,
                widths: None,
                ascent: None,
                descent: None,
                codes: None,
                cid: None,
            }],
            needs: None,
            bind: false,
        });
    };
    let key = field_da_key(core, app)?;
    let mut resources = resolve_dr_fonts(core);
    let needs = match app.font {
        FieldFont::Standard(f) => {
            // The face this command adds to `/DR`, so the builder lays
            // out with it rather than falling back to Helvetica.
            if !resources.iter().any(|r| r.name == key) {
                resources.push(FontResource {
                    name: key.clone(),
                    font: f,
                    widths: None,
                    ascent: None,
                    descent: None,
                    codes: None,
                    cid: None,
                });
            }
            Some(f)
        }
        FieldFont::Resource(_) => None,
    };
    Ok(CreationDa {
        da: pdfcer_fonts::vartext::default_appearance_string(&key, app.size, app.color),
        resources,
        needs,
        bind: true,
    })
}

/// What a creation verb draws and writes its variable text with.
pub struct CreationDa {
    /// The `/DA` string.
    pub da: Vec<u8>,
    /// The fonts the appearance builder resolves the `/DA` name against.
    pub resources: Vec<FontResource>,
    /// A standard-14 face `/AcroForm /DR /Font` must gain for `da` to resolve.
    pub needs: Option<Std14>,
    /// Whether the built stream's fonts are pointed at `/DR`.
    pub bind: bool,
}
