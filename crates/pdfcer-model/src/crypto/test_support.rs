//! Synthetic fixtures for the attachments-only crypt-filter shape, at `/V` 4
//! (RC4-128, AESV2) and `/V` 5 (AESV3)
//! (ISO 32000-1 §7.6.5): built here so every crate's tests share one builder.

use super::aes::encrypt_cbc_256;
use super::encrypt::{assemble_permissions, build_aes256_r6};
use super::r6::A13Reading;
use super::rng::RngError;
use super::standard::{Cipher, EncryptionConfig, PermissionBit};
use crate::object::{Dict, Name, ObjId, Object};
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

/// The algorithm the fixture's `/StdCF` crypt filter uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    /// `/V 4 /R 4`, `/CFM /V2`: RC4 with a 128-bit key.
    Rc4,
    /// `/V 4 /R 4`, `/CFM /AESV2`: AES-128.
    Aes128,
    /// `/V 5 /R 6`, `/CFM /AESV3`: AES-256.
    Aes256,
}

/// The fixture's first `/ID` element.
const ID0: [u8; 16] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
];
/// The fixed IV every AES payload of the fixture uses.
const IV: [u8; 16] = [7u8; 16];

/// A one-page, one-attachment AES-256 PDF encrypted with user password
/// `password` (owner password the same, §7.6.3.1) in the given [`Shape`].
///
/// # Errors
///
/// [`FixtureError`] if the OS random-number generator is unavailable or the
/// fixture does not build.
pub fn attachments_only_pdf(password: &[u8], shape: Shape) -> Result<Vec<u8>, FixtureError> {
    attachments_only_pdf_as(password, shape, Algo::Aes256)
}

/// A `/V 4 /R 4` encryption dictionary for user password `password` whose
/// `/StdCF` filter is `cipher`, and the encryptor for one object's data.
/// `/O` is arbitrary: only the user password opens the fixture.
fn build_v4(password: &[u8], p: i32, cipher: Cipher) -> Result<(Object, Encryptor), FixtureError> {
    let name = |n: &[u8]| Object::Name(Name(n.to_vec()));
    let mut filter = Dict::new();
    let cfm: &[u8] = if cipher == Cipher::Rc4 {
        b"V2"
    } else {
        b"AESV2"
    };
    filter.insert(Name(b"CFM".to_vec()), name(cfm));
    filter.insert(Name(b"AuthEvent".to_vec()), name(b"DocOpen"));
    filter.insert(Name(b"Length".to_vec()), Object::Integer(16));
    let mut filters = Dict::new();
    filters.insert(Name(b"StdCF".to_vec()), Object::Dict(filter));
    let mut d = Dict::new();
    d.insert(Name(b"Filter".to_vec()), name(b"Standard"));
    d.insert(Name(b"V".to_vec()), Object::Integer(4));
    d.insert(Name(b"R".to_vec()), Object::Integer(4));
    d.insert(Name(b"Length".to_vec()), Object::Integer(128));
    d.insert(Name(b"P".to_vec()), Object::Integer(i64::from(p)));
    d.insert(Name(b"O".to_vec()), Object::String(vec![0x4f; 32]));
    d.insert(Name(b"U".to_vec()), Object::String(vec![0; 32]));
    d.insert(Name(b"CF".to_vec()), Object::Dict(filters));
    d.insert(Name(b"StmF".to_vec()), name(b"StdCF"));
    d.insert(Name(b"StrF".to_vec()), name(b"StdCF"));
    let draft = EncryptionConfig::parse(&d, &|_| None).map_err(|_| FixtureError::Build)?;
    let key = draft.file_key_from_user_password(password, &ID0);
    let mut u = draft.expected_u(&key, &ID0);
    u.resize(32, 0);
    d.insert(Name(b"U".to_vec()), Object::String(u));
    let config = EncryptionConfig::parse(&d, &|_| None).map_err(|_| FixtureError::Build)?;
    let (file_key, _) = config
        .authenticate(Some(password), &ID0)
        .ok_or(FixtureError::Build)?;
    let enc = move |num: u32, data: &[u8]| file_key.encrypt_stream(ObjId::new(num, 0), data, &IV);
    Ok((Object::Dict(d), Box::new(enc)))
}

/// Why a fixture could not be built.
#[derive(Debug, thiserror::Error)]
pub enum FixtureError {
    /// The OS random-number generator is unavailable.
    #[error(transparent)]
    Rng(#[from] RngError),
    /// The fixture's own encryption dictionary did not parse or authenticate.
    #[error("the fixture's encryption dictionary did not build")]
    Build,
}

/// Encrypts the data of object `num`.
type Encryptor = Box<dyn Fn(u32, &[u8]) -> Vec<u8>>;

/// As [`attachments_only_pdf`], under the chosen [`Algo`].
///
/// # Errors
///
/// [`FixtureError`] if the OS random-number generator is unavailable or the
/// fixture does not build.
pub fn attachments_only_pdf_as(
    password: &[u8],
    shape: Shape,
    algo: Algo,
) -> Result<Vec<u8>, FixtureError> {
    let p = assemble_permissions(&[
        PermissionBit::Print,
        PermissionBit::ModifyContents,
        PermissionBit::Annotate,
        PermissionBit::Assemble,
    ]);
    let (mut dict, enc): (Object, Encryptor) = match algo {
        Algo::Rc4 => build_v4(password, p, Cipher::Rc4)?,
        Algo::Aes128 => build_v4(password, p, Cipher::Aes128)?,
        Algo::Aes256 => {
            let built = build_aes256_r6(password, password, p, true, A13Reading::default())?;
            let key = built.file_key;
            (
                built.encrypt_dict(),
                Box::new(move |_, data: &[u8]| encrypt_cbc_256(&key, &IV, data)),
            )
        }
    };
    let all = matches!(shape, Shape::Everything | Shape::StreamsToo);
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
    let content = if all {
        enc(4, CONTENT)
    } else {
        CONTENT.to_vec()
    };
    let attachment = enc(5, ATTACHMENT);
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
