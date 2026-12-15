//! Promoting the inline font dictionaries in the AcroForm `/DR` to indirect
//! objects, so a widget's `/DA` can name them (ISO 32000-1 §12.7.3.1).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::host::FormHost;
use super::{FormEditError, acroform_write, guard};

/// The inline font dictionaries of `/AcroForm /DR /Font`, keyed by resource
/// name.
fn inline_dr_fonts(core: &SessionCore) -> Vec<(Vec<u8>, Dict)> {
    let g = core;
    let fonts = g
        .trailer_entry(b"Root")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|root| root.get(b"AcroForm"))
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|af| af.get(b"DR"))
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|dr| dr.get(b"Font"))
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict);
    fonts
        .map(|f| {
            f.0.iter()
                .filter_map(|(k, v)| match v {
                    Object::Dict(d) => Some((k.as_bytes().to_vec(), d.clone())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Body of `EditSession::promote_inline_dr_fonts`.
///
/// # Errors
///
/// As that verb.
pub fn promote_inline_dr_fonts<H: FormHost + ?Sized>(host: &mut H) -> Result<usize, FormEditError> {
    guard::fill_guards(host.core())?;
    let inline = inline_dr_fonts(host.core());
    if inline.is_empty() {
        return Ok(0);
    }
    // Plan the ids first, consume them only once the writes are built.
    let mut next = host.core().next_number;
    let mut promoted: Vec<(Vec<u8>, ObjId)> = Vec::new();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    for (key, dict) in inline {
        let num = next.ok_or(FormEditError::ObjectNumbersExhausted)?;
        next = num.checked_add(1);
        let id = ObjId::new(num, 0);
        objects.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(dict)),
        });
        promoted.push((key, id));
    }
    let holder_writes = acroform_write(host.core(), &mut |af| {
        let Some(Object::Dict(mut dr)) = af.get(b"DR").cloned() else {
            return;
        };
        let Some(Object::Dict(mut fonts)) = dr.get(b"Font").cloned() else {
            return;
        };
        for (key, id) in &promoted {
            fonts.insert(Name::from(key.as_slice()), Object::Reference(*id));
        }
        dr.insert(Name::from(b"Font"), Object::Dict(fonts));
        af.insert(Name::from(b"DR"), Object::Dict(dr));
    })?;
    objects.extend(holder_writes);
    for _ in &promoted {
        host.core_mut()
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?;
    }
    let count = promoted.len();
    apply::commit(
        host,
        Command {
            kind: CommandKind::PromoteInlineDrFonts,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(count)
}
