//! What an embedded file stream says about its file besides the bytes (the
//! media type `/Subtype` and the `/Params` dates, ISO 32000-2 §7.11.4,
//! Tables 45 and 46), and the objects every route that embeds a file writes.

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::filters::flate;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::session::SessionCore;

/// The media type written as an embedded file's `/Subtype`: looked up from
/// the name's extension in a fixed table of common types (RFC 2046 names, as
/// Table 45 asks), or `None` for anything else, in which case no `/Subtype`
/// is written.
///
/// The extension is matched case-insensitively. The table, not content
/// sniffing, decides: the name is what the operator chose to call the file.
///
/// # Examples
///
/// ```
/// use pdfcer_attach::embed::media_type_for_name;
///
/// assert_eq!(media_type_for_name("table.CSV"), Some("text/csv"));
/// assert_eq!(media_type_for_name("notes.unknownext"), None);
/// ```
pub fn media_type_for_name(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "htm" | "html" => "text/html",
        "xml" => "application/xml",
        "json" => "application/json",
        "zip" => "application/zip",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "rtf" => "application/rtf",
        "eml" => "message/rfc822",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    };
    Some(mime)
}

/// Write `/Subtype` (when the name has a known media type) on an embedded
/// file stream dictionary, and the dates (when one is given) on its
/// `/Params`. The name writer escapes the media type's `/` as `#2F`
/// (§7.3.5), as Table 45 requires.
fn describe_embedded_file(file_dict: &mut Dict, params: &mut Dict, name: &str, date: Option<&str>) {
    if let Some(m) = media_type_for_name(name) {
        file_dict.insert(
            Name::from(b"Subtype"),
            Object::Name(Name(m.as_bytes().to_vec())),
        );
    }
    if let Some(d) = date {
        params.insert(
            Name::from(b"ModDate"),
            Object::String(d.as_bytes().to_vec()),
        );
        params.insert(
            Name::from(b"CreationDate"),
            Object::String(d.as_bytes().to_vec()),
        );
    }
}

/// The embedded file stream (§7.11.4, Table 45/46: Flate, `/Params /Size` =
/// the uncompressed length, plus the media type and dates) and the file
/// specification dictionary that points at it (§7.11.3, Table 44: `/F`,
/// `/UF`, `/EF << /F /UF >>`, optional `/Desc`), for a stream to be written
/// as `file_id`. `meta` is `(description, date)`. Shared by every route.
pub fn embedded_file_objects(
    core: &mut SessionCore,
    name: &str,
    bytes: &[u8],
    meta: (Option<&str>, Option<&str>),
    file_id: ObjId,
) -> (Object, Dict) {
    let (description, date) = meta;
    let encoded = flate::encode(bytes);
    let mut params = Dict::new();
    params.insert(
        Name::from(b"Size"),
        Object::Integer(i64::try_from(bytes.len()).unwrap_or(i64::MAX)),
    );
    let mut file_dict = Dict::new();
    file_dict.insert(
        Name::from(b"Type"),
        Object::Name(Name::from(b"EmbeddedFile")),
    );
    file_dict.insert(
        Name::from(b"Filter"),
        Object::Name(Name::from(b"FlateDecode")),
    );
    describe_embedded_file(&mut file_dict, &mut params, name, date);
    file_dict.insert(Name::from(b"Params"), Object::Dict(params));
    file_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(encoded.len()).unwrap_or(i64::MAX)),
    );
    let file_span = core.stage_bytes(&encoded);
    let file_stream = Object::Stream(Stream {
        dict: file_dict,
        data_span: file_span,
    });

    // `/F` is a byte string (§7.11.2); `/UF` and `/Desc` are text strings
    // (§7.9.2), so a non-ASCII name reads back as written.
    let mut ef = Dict::new();
    ef.insert(Name::from(b"F"), Object::Reference(file_id));
    ef.insert(Name::from(b"UF"), Object::Reference(file_id));
    let mut spec = Dict::new();
    spec.insert(Name::from(b"Type"), Object::Name(Name::from(b"Filespec")));
    spec.insert(Name::from(b"F"), Object::String(name.as_bytes().to_vec()));
    spec.insert(Name::from(b"UF"), Object::String(encode_text_string(name)));
    spec.insert(Name::from(b"EF"), Object::Dict(ef));
    if let Some(desc) = description {
        spec.insert(
            Name::from(b"Desc"),
            Object::String(encode_text_string(desc)),
        );
    }
    (file_stream, spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_extensions_map_and_unknown_ones_do_not() {
        assert_eq!(media_type_for_name("table.csv"), Some("text/csv"));
        assert_eq!(media_type_for_name("Report.PDF"), Some("application/pdf"));
        assert_eq!(media_type_for_name("a.b.JPEG"), Some("image/jpeg"));
        assert_eq!(media_type_for_name("notes.unknownext"), None);
        assert_eq!(media_type_for_name("README"), None);
        assert_eq!(media_type_for_name("trailing."), None);
    }
}
