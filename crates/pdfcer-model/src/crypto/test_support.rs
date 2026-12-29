//! Synthetic AES-256 fixtures for the attachments-only crypt-filter shape
//! (ISO 32000-1 §7.6.5): built here so every crate's tests share one builder.

use super::aes::encrypt_cbc_256;
use super::encrypt::{assemble_permissions, build_aes256_r6};
use super::r6::A13Reading;
use super::rng::RngError;
use super::standard::PermissionBit;
use crate::object::{Name, ObjId, Object};
use crate::writer::IdentityEncoder;
use crate::writer::serialize::write_object;

/// The attachment's plaintext.
pub const ATTACHMENT: &[u8] = b"secret attachment bytes";
/// The page's content stream, which carries the text `Hello`.
pub const CONTENT: &[u8] = b"BT /F1 12 Tf 72 720 Td (Hello) Tj ET";

/// Which parts of the fixture the encryption dictionary routes to `/StdCF`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `/StmF` `/StrF` `/Identity`, `/EFF /StdCF`; the embedded file carries
    /// its own `[/Crypt]` filter naming `/StdCF` (what pypdf writes).
    EffExplicitCrypt,
    /// As [`Shape::EffExplicitCrypt`] but the embedded file has no `/Crypt`
    /// of its own, so `/EFF` alone governs it.
    EffOnly,
    /// `/StmF` and `/StrF` `/StdCF`: the pages are encrypted too.
    Everything,
    /// `/StmF /StdCF`, `/StrF /Identity`: streams encrypted, strings clear.
    StreamsToo,
}

/// A one-page, one-attachment PDF encrypted with user password `password`
/// (owner password the same, §7.6.3.1) in the given [`Shape`].
///
/// # Errors
///
/// [`RngError`] if the OS random-number generator is unavailable.
pub fn attachments_only_pdf(password: &[u8], shape: Shape) -> Result<Vec<u8>, RngError> {
    let p = assemble_permissions(&[PermissionBit::Print, PermissionBit::ModifyContents]);
    let built = build_aes256_r6(password, password, p, true, A13Reading::default())?;
    let iv = [7u8; 16];
    let enc = |data: &[u8]| encrypt_cbc_256(&built.file_key, &iv, data);
    let all = matches!(shape, Shape::Everything | Shape::StreamsToo);
    let mut dict = built.encrypt_dict();
    if let Object::Dict(d) = &mut dict {
        let ident = || Object::Name(Name(b"Identity".to_vec()));
        if !all {
            d.insert(Name(b"StmF".to_vec()), ident());
        }
        if shape != Shape::Everything {
            d.insert(Name(b"StrF".to_vec()), ident());
        }
        d.insert(Name(b"EFF".to_vec()), Object::Name(Name(b"StdCF".to_vec())));
    }
    let mut encrypt = Vec::new();
    write_object(&mut encrypt, &dict, ObjId::new(7, 0), &[], &IdentityEncoder);
    let content = if all { enc(CONTENT) } else { CONTENT.to_vec() };
    let attachment = enc(ATTACHMENT);
    let crypt = if shape == Shape::EffExplicitCrypt {
        " /Filter [/Crypt] /DecodeParms [<< /Name /StdCF >>]"
    } else {
        ""
    };
    let objects: Vec<(u32, Vec<u8>)> = vec![
        (1, b"<< /Type /Catalog /Pages 2 0 R /Names << /EmbeddedFiles 6 0 R >> >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>".to_vec()),
        (4, stream(b"", &content)),
        (5, stream(format!("/Type /EmbeddedFile{crypt}").as_bytes(), &attachment)),
        (6, b"<< /Names [(a.txt) << /Type /Filespec /F (a.txt) /EF << /F 5 0 R >> >>] >>".to_vec()),
        (7, encrypt),
    ];
    Ok(assemble(&objects))
}

fn stream(extra: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {} ", data.len()).into_bytes();
    out.extend_from_slice(extra);
    out.extend_from_slice(b" >>\nstream\n");
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

fn assemble(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let size = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    let id = "<00112233445566778899aabbccddeeff>";
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {size} /Root 1 0 R /Encrypt 7 0 R /ID [{id} {id}] >>\n\
             startxref\n{xref_at}\n%%EOF\n"
        )
        .as_bytes(),
    );
    buf
}
