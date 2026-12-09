//! Renaming the resources a content stream uses, so the stream can be drawn
//! under another resource dictionary (grouping, ungrouping, inlining a form).
#![allow(clippy::arithmetic_side_effects)] // moved from core unchanged (decision 230): baselined debt

use pdfcer_model::content::{ContentStream, ContentTokenKind};
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::span::ByteSpan;

/// One resource name a content stream uses, as [`rewrite_with`] reports it.
pub struct ResourceUse<'a> {
    /// The resource category (`Font`, `XObject`, …).
    pub category: &'static [u8],
    /// The name, decoded.
    pub name: &'a [u8],
    /// The name as written after its `/`, escapes intact.
    pub raw: &'a [u8],
    /// Inside an inline image's parameters, where it cannot be renamed.
    pub inline: bool,
}

/// `content` with each resource name `rename` answers replaced by the
/// answer (written after a `/`, so it must already be escaped), closed so
/// it cannot leak graphics or marked-content state into what follows.
///
/// # Errors
///
/// Why the content cannot stand in another stream: unbalanced `Q`, `ET` or
/// `EMC`, an unterminated text object, or an inline image whose colour
/// space `rename` wants replaced.
pub fn rewrite_with(
    content: &ContentStream,
    rename: &mut dyn FnMut(ResourceUse<'_>) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, &'static str> {
    let buf = &content.buf;
    let mut edits: Vec<(ByteSpan, Vec<u8>)> = Vec::new();
    let mut depth = Depth::default();
    let mut run_start = 0usize;
    for (i, tok) in content.tokens.iter().enumerate() {
        match &tok.kind {
            ContentTokenKind::Operand(_) => continue,
            ContentTokenKind::InlineImage { params, .. } => {
                let named = named_colour_space(params).and_then(|name| {
                    rename(ResourceUse {
                        category: b"ColorSpace",
                        name,
                        raw: name,
                        inline: true,
                    })
                });
                if named.is_some() {
                    return Err("an inline image in it names a colour space resource");
                }
            }
            _ => {
                let op = buf
                    .get(tok.span.start..tok.span.start + tok.span.len)
                    .unwrap_or(&[]);
                depth.step(op)?;
                if let Some((at, category)) = resource_operand(content, op, run_start, i)
                    && let Some(operand) = content.tokens.get(at)
                    && let ContentTokenKind::Operand(Object::Name(name)) = &operand.kind
                {
                    let raw = buf
                        .get(operand.span.start + 1..operand.span.start + operand.span.len)
                        .unwrap_or(&[]);
                    let used = ResourceUse {
                        category,
                        name: name.as_bytes(),
                        raw,
                        inline: false,
                    };
                    if let Some(new) = rename(used) {
                        edits.push((operand.span, [&b"/"[..], &new].concat()));
                    }
                }
            }
        }
        run_start = i + 1;
    }
    if depth.bt != 0 {
        return Err("it ends inside a text object");
    }
    let mut out = splice_spans(buf, &mut edits);
    out.extend(std::iter::repeat_n(&b"\nEMC"[..], depth.mc).flatten());
    out.extend(std::iter::repeat_n(&b"\nQ"[..], depth.q).flatten());
    Ok(out)
}

/// Open `q`, `BT` and marked-content levels.
#[derive(Default)]
struct Depth {
    q: usize,
    bt: usize,
    mc: usize,
}

impl Depth {
    fn step(&mut self, op: &[u8]) -> Result<(), &'static str> {
        let down = |n: &mut usize, why: &'static str| -> Result<(), &'static str> {
            *n = n.checked_sub(1).ok_or(why)?;
            Ok(())
        };
        match op {
            b"q" => self.q += 1,
            b"Q" => down(&mut self.q, "its q/Q operators are unbalanced")?,
            b"BT" => self.bt += 1,
            b"ET" => down(&mut self.bt, "its BT/ET operators are unbalanced")?,
            b"BMC" | b"BDC" => self.mc += 1,
            b"EMC" => down(&mut self.mc, "its marked content is unbalanced")?,
            _ => {}
        }
        Ok(())
    }
}

/// An inline image's `/ColorSpace` when it is a resource name rather than a
/// device space (§8.9.7: a name other than a device space is looked up in
/// the `/ColorSpace` resources).
fn named_colour_space(params: &Dict) -> Option<&[u8]> {
    params
        .get(b"ColorSpace")
        .and_then(Object::as_name)
        .map(Name::as_bytes)
        .filter(|n| !is_device_space(n))
}

fn is_device_space(name: &[u8]) -> bool {
    matches!(
        name,
        b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" | b"Pattern"
    )
}

/// The token index and category of the resource-name operand of operator
/// `op` (tokens `start..op_at` are its operands); `None` for an operator
/// taking none, or one naming a device colour space.
fn resource_operand(
    content: &ContentStream,
    op: &[u8],
    start: usize,
    op_at: usize,
) -> Option<(usize, &'static [u8])> {
    let last = op_at.checked_sub(1).filter(|&l| l >= start);
    let (at, category): (Option<usize>, &'static [u8]) = match op {
        b"Tf" => (Some(start).filter(|&s| s < op_at), b"Font"),
        b"Do" => (last, b"XObject"),
        b"gs" => (last, b"ExtGState"),
        b"cs" | b"CS" => (last, b"ColorSpace"),
        b"scn" | b"SCN" => (last, b"Pattern"),
        b"sh" => (last, b"Shading"),
        b"BDC" | b"DP" => (Some(start + 1).filter(|&s| s < op_at), b"Properties"),
        _ => return None,
    };
    let at = at?;
    let ContentTokenKind::Operand(Object::Name(name)) = &content.tokens.get(at)?.kind else {
        return None;
    };
    if category == b"ColorSpace" && is_device_space(name.as_bytes()) {
        return None;
    }
    Some((at, category))
}

/// `buf` with each span replaced. Spans must not overlap.
pub fn splice_spans(buf: &[u8], edits: &mut [(ByteSpan, Vec<u8>)]) -> Vec<u8> {
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = Vec::with_capacity(buf.len());
    let mut at = 0usize;
    for (span, bytes) in edits.iter() {
        if span.start < at {
            continue;
        }
        out.extend_from_slice(buf.get(at..span.start).unwrap_or(&[]));
        out.push(b'\n');
        out.extend_from_slice(bytes);
        out.push(b'\n');
        at = span.start + span.len;
    }
    out.extend_from_slice(buf.get(at..).unwrap_or(&[]));
    out
}
