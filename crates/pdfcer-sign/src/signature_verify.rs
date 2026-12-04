//! Signature **verification** — the integrity stage of ISO 32000-1 §12.8,
//! with coverage alongside it and trust named as unchecked.
//!
//! Spec sources, PDF-spec RAG: `iso32000__s__12.8.md` (the byte-range
//! coverage model and the two-stage validation model this module's sibling
//! [`crate::signature`] already enacts), `iso32000__s__12.8.3.md` (Table 252
//! in full, §12.8.3.3's PKCS#7 subfilters, 2.0's CAdES clause, the RFC 5652
//! mechanics `SI-C1`–`SI-C4`) and the derived consolidator
//! `iso32000__ref__signature_verification.md`. Identifiers like `SI-W1`
//! below are that RAG's, so a reader can find the sentence a check enacts.
//!
//! # The three facts, kept apart
//!
//! [`SignatureVerdict`] carries three independent answers, because they
//! fail independently and an operator must know which one did:
//!
//! | fact | question | answered by |
//! |---|---|---|
//! | [`Integrity`] | are the signed bytes unaltered, and is the signature over them genuine? | this module: digest over `/ByteRange` vs `messageDigest`, then the CMS signature over the signed attributes against the signer's own embedded certificate |
//! | coverage | does the signed range reach the end of the file, or was something appended after signing? | [`crate::signature::ByteRangeCoverage`], computed here from the same `/ByteRange` |
//! | [`Trust`] | is the signer who they claim, and were they entitled? | **nobody, yet** — [`Trust::NotChecked`], said in those words |
//!
//! The first cut answers the first two. "The bytes under this signature
//! have not been altered, and nothing was appended after it" is a real
//! answer and needs no certificate store; the trust question is the one that
//! drags in a store, chain building, revocation and time, and the request
//! that drove this module (pdfcer-gui, 2026-09-03) asked in as many words that
//! it not block the integrity one. A shell **must not** render
//! `Integrity::Verified` as "valid" or "signed by X": the certificate's
//! subject is carried as a *claim* ([`SignatureVerdict::signer_subject`])
//! for exactly that reason.
//!
//! # What "integrity" checks, per subfilter (`SI-W1`, `SI-W2`, `SI-C3`)
//!
//! Let `D` be the bytes selected by `/ByteRange`, and `H` the signer's
//! `digestAlgorithm`.
//!
//! - **`adbe.pkcs7.detached`** and **`ETSI.CAdES.detached`**: `H(D)` must equal
//!   the `messageDigest` signed attribute; `eContent` must be absent.
//! - **`adbe.pkcs7.sha1`**: the `eContent` must equal `SHA1(D)` (twenty
//!   bytes — the inner hash is pinned to SHA-1 by the subfilter name, Table
//!   257 footnote b), and `H(eContent)` must equal `messageDigest`.
//! - **`ETSI.RFC3161`** (a `/DocTimeStamp`, ISO 32000-2 §12.8.5): `Contents`
//!   is a `TimeStampToken`; its `TSTInfo.messageImprint` must equal `D`
//!   hashed under the imprint's own algorithm, and `H(TSTInfo)` must equal
//!   `messageDigest`. The TSA's `genTime` is reported as the signing time.
//! - **`adbe.x509.rsa_sha1`**, anything else: reported as
//!   [`Integrity::Unverifiable`] by name. Nothing is guessed.
//!
//! Then, for every subfilter: the `content-type` attribute must be `id-data`
//! (`id-ct-TSTInfo` for `ETSI.RFC3161`; RFC 5652 §5.6), and the signature value must verify over
//! `DER(SET OF signedAttrs)` — the `[0]` tag in the file rewritten to `0x31`
//! (`SI-C2`) — with the signer's certificate's key. RSA PKCS#1 v1.5 (the
//! hash is the one `digestAlgorithm` names, `SI-W13`), RSASSA-PSS (params
//! from the `AlgorithmIdentifier`, RFC 4055) and ECDSA on P-256/P-384 are
//! implemented in-crate ([`pdfcer_model::crypto::rsa`], [`pdfcer_model::crypto::ecdsa`]);
//! any other key or curve is *unverifiable, by name*.
//!
//! # The hole (`SI-W3`, `SI-W4`, `SI-A3`; geometry checks `G1`–`G10`)
//!
//! `/ByteRange [0 a b c]` excludes `[a, b)`, which "shall fit precisely" the
//! `/Contents` hex string including its `<` `>` delimiters. That is checked
//! against the FILE bytes, not the parsed object: `bytes[a] == '<'`,
//! `bytes[b-1] == '>'`, only hex digits and white space between. The DER is
//! decoded from those bytes and parsed by its own length; trailing padding
//! is ignored and disclosed when it is not zeros. More than two pairs is
//! conforming (`G7`): exactly one gap must be the `/Contents` token, and
//! every other gap is DISCLOSED with its extent, because it is bytes inside
//! the signed span the signature does not cover. A first pair not at 0
//! (`G8`) and an ETSI signature that does not reach EOF (`G10`) are
//! disclosed too — the first is a `should`, the second a `shall`, and the
//! notes say which.
//!
//! The verdict vocabulary here is pdfcer's own. ETSI EN 319 102-1 defines
//! `TOTAL-PASSED` / `TOTAL-FAILED` / `INDETERMINATE` for the *full*
//! validation including trust; when the trust stage lands, its names are
//! the ones to align to (spec RAG `SV-A5`), not these.
//!
//! # Which signatures
//!
//! Every `/FT /Sig` field with a `/V` — the same census
//! [`crate::signature::byte_range_coverage`] walks, so the two lists index
//! identically. A signature dictionary reachable only from `/Perms` (no
//! field) is not listed; the certification census covers it.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use crate::signature::ByteRangeCoverage;
use pdfcer_model::crypto::ecdsa::{Curve, EcPublicKey};
use pdfcer_model::crypto::rsa::{Hash, RsaPublicKey};
use pdfcer_model::crypto::{bignum::Uint, sha1::sha1};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;
use pdfcer_pkix::cms::{self, PublicKey, hash_for, oid, pss_params};

/// Whether the signed bytes are what the signer signed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Integrity {
    /// The digest over the byte range matches what the signer signed, and
    /// the signature over the signed attributes verifies with the signer's
    /// own certificate. **Not** "valid": see [`Trust`].
    Verified {
        /// The digest algorithm the signer used (`"SHA-256"`, …). Carried
        /// so a shell can disclose a SHA-1 signature as verified-with-a-weak
        /// digest rather than hide it.
        digest_algorithm: &'static str,
        /// The signature algorithm, for the same disclosure
        /// (`"RSA PKCS#1 v1.5, 2048-bit"`, `"ECDSA P-256"`, …).
        signature_algorithm: String,
    },
    /// The digest over the byte range does NOT match the signed
    /// `messageDigest`: the covered bytes were altered after signing.
    DigestMismatch,
    /// The covered bytes are what was signed, but the signature value does
    /// not verify with the signer's certificate — the signature itself, or
    /// the certificate, or the signed attributes were altered.
    SignatureInvalid,
    /// pdfcer could not reach a verdict, and says why: a subfilter or
    /// algorithm it does not implement, a malformed CMS, a missing
    /// certificate, a hole that does not fit the range. Never reported as
    /// either of the other three.
    Unverifiable {
        /// The reason, in operator terms.
        reason: String,
    },
}

/// Whether the signer is who the certificate claims and was entitled to sign.
///
/// [`NotChecked`](Trust::NotChecked) is the default: no trust anchors were
/// supplied. When anchors ARE supplied (`Pass 10.3`, an opt-in read of an
/// installed Acrobat's trust store), the other variants report whether the
/// signer chains, BY SIGNATURE, to one of them. A [`Trusted`](Trust::Trusted)
/// verdict checks signature linkage, RFC 5280 CA/key-usage constraints, and —
/// when a signing-time clock is available — certificate validity dates
/// (`Pass 10.5`); revocation is not part of it — see
/// [`SignatureVerdict::revocation`], which uses only the CRLs and OCSP
/// responses in hand. The verdict's own note says exactly what ran.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trust {
    /// No trust store, no chain building, no revocation, no time check.
    /// The certificate's subject and validity dates are reported as claims.
    NotChecked,
    /// The signer chains, by valid signatures, to a trusted anchor, and RFC
    /// 5280 CA/key-usage constraints held. NOT a revocation verdict, and only a
    /// validity-date verdict when `validity_checked` (see the type docs and note).
    Trusted {
        /// The trusted anchor's subject the chain terminated at.
        anchor_subject: String,
        /// That anchor's `/Source` provenance (`AATL`/`EUTL`/`ADBE`).
        source: Vec<String>,
        /// Whether certificate validity dates were checked against the signing
        /// time. `false` means no clock was available, so expiry was NOT checked
        /// (revocation is never checked this build — pdfcer-core has no network).
        validity_checked: bool,
    },
    /// Trust was evaluated and the signer does NOT chain to a trusted anchor
    /// (a valid signature can still be *untrusted* — "valid but untrusted").
    Untrusted {
        /// Why (incomplete chain, untrusted root, bad link signature, …).
        reason: String,
    },
    /// Trust was requested but the signer's certificate could not be parsed,
    /// so trust could not even be attempted. Distinct from `Untrusted`.
    SignerUnknown,
}

/// The verdict on one signature field.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignatureVerdict {
    /// The signature field's fully qualified name.
    pub field_name: Option<String>,
    /// `/SubFilter`, as written.
    pub sub_filter: Option<String>,
    /// The integrity verdict (module docs).
    pub integrity: Integrity,
    /// What the `/ByteRange` covers, against the file's real length.
    pub coverage: ByteRangeCoverage,
    /// Always [`Trust::NotChecked`] this build.
    pub trust: Trust,
    /// The signer certificate's subject (`CN=…, O=…`), a CLAIM.
    pub signer_subject: Option<String>,
    /// The signer certificate's issuer, a claim.
    pub signer_issuer: Option<String>,
    /// The certificate's validity window, ISO-8601, claims.
    pub cert_not_before: Option<String>,
    pub cert_not_after: Option<String>,
    /// The `signingTime` signed attribute (the signer's clock), ISO-8601.
    pub signing_time: Option<String>,
    /// The signature dictionary's `/Name`, `/M`, `/Reason`, `/Location` —
    /// what the signer WROTE, none of it verified (Table 252 `SI-T9`–`T12`).
    pub name: Option<String>,
    pub date: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    /// `Some(P)` when this is a **certification** signature — its
    /// `/Reference` holds a `SigRef` with `/TransformMethod /DocMDP`
    /// (§12.8.2.2); `P` defaults to 2 when the transform parameters omit it
    /// (Table 254). `None` for an approval signature. (`Pass 10.12`)
    pub certification: Option<u8>,
    /// Disclosures: a weak digest, non-zero padding, an odd CMS version,
    /// extra signers — everything the operator cannot see from the verdict.
    pub notes: Vec<String>,
    /// Where each embedded certificate says its revocation status can be
    /// fetched — the signer's first, then the others in CMS order; a
    /// certificate naming no location is omitted. Nothing here was fetched:
    /// `pdfcer-core` has no network, so these are what a shell would fetch
    /// to check revocation.
    pub revocation_sources: Vec<RevocationSources>,
    /// What the available CRLs and OCSP responses say about the signer's
    /// chain: those in the document's `/DSS` and any the caller supplied
    /// ([`verify_all_with_revocation`]). Independent of [`trust`](Self::trust):
    /// each certificate is checked against evidence its issuer vouches for,
    /// whether or not that issuer is trusted.
    pub revocation: Revocation,
}

/// What certificate revocation lists (RFC 5280 §5) and OCSP responses
/// (RFC 6960) say about a signer's chain.
///
/// Every certificate from the signer up to, not including, a self-signed
/// root (or a trust anchor, when anchors were given) is checked against the
/// evidence for it. A CRL is used only if its signature verifies with the
/// issuer's key, the issuer may sign CRLs, it is a complete (not delta, not
/// indirect) CRL covering the certificate and it carries no unrecognised
/// critical extension. An OCSP response is used only if it answers for this
/// exact certificate and is signed by the issuer or by a responder the issuer
/// authorised (`id-kp-OCSPSigning`, RFC 6960 §4.2.2.2) that is itself shown
/// not revoked (`ocsp-nocheck`, or a usable CRL). Either must — when the
/// signature has a signing time — not have expired before it. Any usable
/// answer saying revoked wins over every good one. Nothing is fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Revocation {
    /// No CRL or OCSP response was available: none in `/DSS`, none supplied.
    NotChecked,
    /// Every certificate in the chain was covered by a usable CRL or OCSP
    /// response not showing it revoked. Signer first.
    Good {
        /// One entry per certificate checked.
        checked: Vec<RevocationCheck>,
    },
    /// A usable CRL or OCSP response shows a certificate in the chain revoked.
    Revoked {
        /// The revoked certificate's subject.
        subject: String,
        /// The `revocationDate`, ISO-8601.
        date: Option<String>,
        /// The `reasonCode` as RFC 5280 names it (`keyCompromise`, …).
        reason: Option<String>,
        /// Whether `date` is at or before the signing time (the CMS
        /// `signingTime`, else `/M`); `None` when either is unknown. Both are
        /// the signer's own claim.
        before_signing: Option<bool>,
        /// Whether a CRL or an OCSP response said so.
        kind: RevocationKind,
        /// Where it came from.
        source: RevocationSource,
    },
    /// Evidence was available but the chain could not be fully checked.
    Undetermined {
        /// Why, in operator terms.
        reason: String,
    },
}

/// One certificate a CRL or OCSP response showed was not revoked.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RevocationCheck {
    /// The certificate's subject.
    pub subject: String,
    /// Whether a CRL or an OCSP response answered — the newest usable one.
    pub kind: RevocationKind,
    /// Where it came from.
    pub source: RevocationSource,
    /// Its `thisUpdate`, ISO-8601.
    pub this_update: Option<String>,
    /// Its `nextUpdate`; `None` when it states none (RFC 5280 §5.1.2.5
    /// requires one on a CRL; on an OCSP response, RFC 6960 §4.2.2.1 makes
    /// its absence mean newer information is always available). pdfcer still
    /// uses such evidence and reports the absence here.
    pub next_update: Option<String>,
}

/// Which kind of revocation evidence answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RevocationKind {
    /// A certificate revocation list (RFC 5280 §5).
    Crl,
    /// An OCSP response (RFC 6960).
    Ocsp,
}

impl RevocationKind {
    /// `"CRL"` or `"OCSP"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crl => "CRL",
            Self::Ocsp => "OCSP",
        }
    }
}

/// Where a CRL or OCSP response came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RevocationSource {
    /// The document's `/DSS` `/CRLs` or `/OCSPs` (ETSI EN 319 142-1 §5.4.2.2).
    Dss,
    /// Supplied by the caller in [`SuppliedRevocation`].
    Supplied,
}

impl RevocationSource {
    /// `"DSS"` or `"supplied"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dss => "DSS",
            Self::Supplied => "supplied",
        }
    }
}

/// Revocation evidence the caller brings — typically fetched by a shell
/// from the locations in [`SignatureVerdict::revocation_sources`].
///
/// ```
/// use pdfcer_sign::signature::SuppliedRevocation;
/// let supplied = SuppliedRevocation::new()
///     .with_crl(vec![0x30, 0x00])
///     .with_ocsp(vec![0x30, 0x00]);
/// assert_eq!(supplied.crls().len(), 1);
/// assert_eq!(supplied.ocsps().len(), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SuppliedRevocation {
    crls: Vec<Vec<u8>>,
    ocsps: Vec<Vec<u8>>,
}

impl SuppliedRevocation {
    /// No evidence.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one DER-encoded CRL (`CertificateList`). Bytes that are not a
    /// CRL are ignored when verifying.
    #[must_use]
    pub fn with_crl(mut self, der: Vec<u8>) -> Self {
        self.crls.push(der);
        self
    }

    /// The CRLs added, in order.
    #[must_use]
    pub fn crls(&self) -> &[Vec<u8>] {
        &self.crls
    }

    /// Add one DER-encoded OCSP response — an `OCSPResponse`, or a bare
    /// `BasicOCSPResponse` as `/DSS` `/OCSPs` holds. Bytes that are not one
    /// are ignored when verifying.
    #[must_use]
    pub fn with_ocsp(mut self, der: Vec<u8>) -> Self {
        self.ocsps.push(der);
        self
    }

    /// The OCSP responses added, in order.
    #[must_use]
    pub fn ocsps(&self) -> &[Vec<u8>] {
        &self.ocsps
    }

    fn is_empty(&self) -> bool {
        self.crls.is_empty() && self.ocsps.is_empty()
    }
}

/// The most `/DSS` `/Certs`, `/CRLs` or `/OCSPs` entries read, each.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub const MAX_DSS_ITEMS: usize = 4096;

/// The document's `/DSS` certificates, CRLs and OCSP responses, decoded.
#[derive(Default)]
struct DssData {
    certs: Vec<Vec<u8>>,
    crls: Vec<Vec<u8>>,
    ocsps: Vec<Vec<u8>>,
}

impl DssData {
    fn has_revocation(&self) -> bool {
        !self.crls.is_empty() || !self.ocsps.is_empty()
    }
}

fn dss_data<G: ObjectGraph + ?Sized>(graph: &G, bytes: &[u8]) -> DssData {
    let mut out = DssData::default();
    let Some(dss) = graph
        .catalog_dict()
        .and_then(|c| c.get(b"DSS"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
    else {
        return out;
    };
    let source = pdfcer_model::view::StreamSource::Contiguous(bytes);
    let read = |key: &[u8]| -> Vec<Vec<u8>> {
        let Some(items) = dss
            .get(key)
            .map(|o| graph.resolve(o))
            .and_then(Object::as_array)
        else {
            return Vec::new();
        };
        items
            .iter()
            .take(MAX_DSS_ITEMS)
            .filter_map(|item| {
                let Object::Stream(stream) = graph.resolve(item) else {
                    return None;
                };
                let raw = source.slice(stream.data_span)?;
                pdfcer_model::filters::decode_stream(&stream.dict, raw).ok()
            })
            .collect()
    };
    out.certs = read(b"Certs");
    out.crls = read(b"CRLs");
    out.ocsps = read(b"OCSPs");
    out
}

/// The chain's revocation status from `dss` and `supplied` evidence.
fn revocation_status(
    signer_der: &[u8],
    sd: &cms::SignedData<'_>,
    dss: &DssData,
    supplied: &SuppliedRevocation,
    anchors: Option<&pdfcer_pkix::trust_store::TrustAnchorSet>,
    at: Option<&str>,
) -> Revocation {
    use pdfcer_pkix::revocation::{ChainRevocation, Evidence, chain_status};
    if !dss.has_revocation() && supplied.is_empty() {
        return Revocation::NotChecked;
    }
    let anchor_ders: Vec<&[u8]> = anchors
        .map(|a| a.anchors.iter().map(|t| t.der.as_slice()).collect())
        .unwrap_or_default();
    let mut pool: Vec<&[u8]> = sd.certificates.clone();
    pool.extend(dss.certs.iter().map(Vec::as_slice));
    pool.extend(anchor_ders.iter().copied());
    let joined = |d: &'_ [Vec<u8>], s: &'_ [Vec<u8>]| -> Vec<Vec<u8>> {
        d.iter().chain(s).cloned().collect()
    };
    let crls = joined(&dss.crls, &supplied.crls);
    let ocsps = joined(&dss.ocsps, &supplied.ocsps);
    let crls: Vec<&[u8]> = crls.iter().map(Vec::as_slice).collect();
    let ocsps: Vec<&[u8]> = ocsps.iter().map(Vec::as_slice).collect();
    // Evidence indexes run DSS first, then supplied, per kind.
    let origin = |e: Evidence| {
        let (kind, i, in_dss) = match e {
            Evidence::Crl(i) => (RevocationKind::Crl, i, dss.crls.len()),
            Evidence::Ocsp(i) => (RevocationKind::Ocsp, i, dss.ocsps.len()),
        };
        let source = if i < in_dss {
            RevocationSource::Dss
        } else {
            RevocationSource::Supplied
        };
        (kind, source)
    };
    match chain_status(signer_der, &pool, &anchor_ders, &crls, &ocsps, at) {
        ChainRevocation::NotRevoked(covered) => Revocation::Good {
            checked: covered
                .into_iter()
                .map(|c| {
                    let (kind, source) = origin(c.evidence);
                    RevocationCheck {
                        subject: c.subject,
                        kind,
                        source,
                        this_update: c.this_update,
                        next_update: c.next_update,
                    }
                })
                .collect(),
        },
        ChainRevocation::Revoked {
            subject,
            evidence,
            date,
            reason,
            before,
        } => {
            let (kind, source) = origin(evidence);
            Revocation::Revoked {
                subject,
                date,
                reason: reason.map(|r| r.as_str().to_owned()),
                before_signing: before,
                kind,
                source,
            }
        }
        ChainRevocation::Undetermined { reason } => Revocation::Undetermined { reason },
    }
}

/// One certificate's revocation locations, as it states them (RFC 5280
/// §4.2.1.13 `cRLDistributionPoints`, §4.2.2.1 `authorityInfoAccess`).
///
/// Every URI is a claim by the certificate, unfetched and unchecked. Only
/// `uniformResourceIdentifier` names of printable ASCII are kept, at most
/// 16 per list; anything else present is counted in `unreadable`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RevocationSources {
    /// The certificate's subject (`CN=…, O=…`).
    pub subject: String,
    /// CRL distribution point URIs.
    pub crl: Vec<String>,
    /// OCSP responder URIs (`id-ad-ocsp`).
    pub ocsp: Vec<String>,
    /// URIs of the issuer's own certificate (`id-ad-caIssuers`) — for
    /// completing a chain the signature did not embed.
    pub ca_issuers: Vec<String>,
    /// Location entries present but not kept (a directory name, a
    /// non-ASCII URI, one past the per-list cap, or malformed DER).
    pub unreadable: usize,
}

impl RevocationSources {
    /// `true` when the certificate named no revocation location at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.crl.is_empty()
            && self.ocsp.is_empty()
            && self.ca_issuers.is_empty()
            && self.unreadable == 0
    }
}

/// The revocation locations of every certificate in `sd`, signer first.
fn revocation_sources(sd: &cms::SignedData<'_>) -> Vec<RevocationSources> {
    let signer = sd.signer_certificate_der();
    let ordered = signer.into_iter().chain(
        sd.certificates
            .iter()
            .copied()
            .filter(|d| Some(*d) != signer),
    );
    ordered
        .filter_map(cms::parse_certificate)
        .map(|c| RevocationSources {
            subject: c.subject,
            crl: c.revocation_uris.crl,
            ocsp: c.revocation_uris.ocsp,
            ca_issuers: c.revocation_uris.ca_issuers,
            unreadable: c.revocation_uris.unreadable,
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// Verify every signature field in `graph`, over the file `bytes` the
/// graph was loaded from. Order and count match
/// [`crate::signature::byte_range_coverage`].
#[must_use]
pub fn verify_all<G: ObjectGraph + ?Sized>(graph: &G, bytes: &[u8]) -> Vec<SignatureVerdict> {
    verify_all_with_trust(graph, bytes, None)
}

/// [`verify_all`] plus **trust evaluation** against `anchors` (`Pass 10.3`).
///
/// When `anchors` is `None`, trust is [`Trust::NotChecked`] (identical to
/// [`verify_all`]). When `Some`, each signature's signer is chained by
/// signature to the anchor pool (e.g. an installed Acrobat's AATL/EUTL store,
/// read opt-in by the shell) and the verdict's [`SignatureVerdict::trust`]
/// reports [`Trust::Trusted`]/[`Untrusted`](Trust::Untrusted)/[`SignerUnknown`](Trust::SignerUnknown).
/// Integrity is unaffected by trust — a signature can be
/// [`Integrity::Verified`] and [`Trust::Untrusted`] (valid but untrusted).
#[must_use]
pub fn verify_all_with_trust<G: ObjectGraph + ?Sized>(
    graph: &G,
    bytes: &[u8],
    anchors: Option<&pdfcer_pkix::trust_store::TrustAnchorSet>,
) -> Vec<SignatureVerdict> {
    verify_all_with_revocation(graph, bytes, anchors, &SuppliedRevocation::new())
}

/// [`verify_all_with_trust`] plus caller-supplied revocation evidence.
///
/// Each verdict's [`SignatureVerdict::revocation`] checks the signer's chain
/// against the document's `/DSS` CRLs and `supplied`'s, at the signing time.
/// Every other verdict field is as [`verify_all_with_trust`] gives it. With
/// `anchors`, a trust anchor ends the chain walk and is itself not checked.
#[must_use]
pub fn verify_all_with_revocation<G: ObjectGraph + ?Sized>(
    graph: &G,
    bytes: &[u8],
    anchors: Option<&pdfcer_pkix::trust_store::TrustAnchorSet>,
    supplied: &SuppliedRevocation,
) -> Vec<SignatureVerdict> {
    let mut out = Vec::new();
    let dss = dss_data(graph, bytes);
    let Some(form) = pdfcer_forms::forms::parse_acroform(graph) else {
        return out;
    };
    for field in &form.fields {
        if field.field_type != Some(pdfcer_forms::forms::FieldType::Signature) {
            continue;
        }
        let Some(dict) = graph
            .resolved(field.id)
            .as_dict()
            .and_then(|d| d.get(b"V"))
            .map(|o| graph.resolve(o))
            .and_then(Object::as_dict)
        else {
            continue;
        };
        let mut verdict = verify_dict(graph, bytes, dict, anchors, &dss, supplied);
        verdict.field_name = Some(field.fully_qualified_name.clone());
        out.push(verdict);
    }
    out
}

/// Verify the `index`-th signature field (in [`verify_all`]'s order).
#[must_use]
pub fn verify<G: ObjectGraph + ?Sized>(
    graph: &G,
    bytes: &[u8],
    index: usize,
) -> Option<SignatureVerdict> {
    verify_all(graph, bytes).into_iter().nth(index)
}

/// The DocMDP `/P` of a signature dictionary's `/Reference` array, if a
/// `SigRef` with `/TransformMethod /DocMDP` is present (§12.8.2.2). Absent
/// `/P` is **2** (Table 254's default — permissive, not locked); the same
/// reading `signature::census` applies, kept in step so the verifier and
/// the census cannot disagree about one file.
fn docmdp_permission<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &pdfcer_model::object::Dict,
) -> Option<u8> {
    let refs = graph.resolve(dict.get(b"Reference")?).as_array()?;
    refs.iter().find_map(|r| {
        let sigref = graph.resolve(r).as_dict()?;
        let method = graph.resolve(sigref.get(b"TransformMethod")?).as_name()?;
        if method.as_bytes() != b"DocMDP" {
            return None;
        }
        Some(
            sigref
                .get(b"TransformParams")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|p| p.get(b"P").map(|o| graph.resolve(o)))
                .and_then(Object::as_int)
                .and_then(|p| u8::try_from(p).ok())
                .filter(|p| (1..=3).contains(p))
                .unwrap_or(2),
        )
    })
}

fn text<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &pdfcer_model::object::Dict,
    key: &[u8],
) -> Option<String> {
    match graph.resolve(dict.get(key)?) {
        Object::String(s) => Some(pdfcer_fonts::textstring::decode_text_string(s).text),
        Object::Name(n) => Some(String::from_utf8_lossy(n.as_bytes()).into_owned()),
        _ => None,
    }
}

/// The verdict on one signature dictionary.
fn verify_dict<G: ObjectGraph + ?Sized>(
    graph: &G,
    bytes: &[u8],
    dict: &pdfcer_model::object::Dict,
    anchors: Option<&pdfcer_pkix::trust_store::TrustAnchorSet>,
    dss: &DssData,
    supplied: &SuppliedRevocation,
) -> SignatureVerdict {
    let sub_filter = text(graph, dict, b"SubFilter");
    let mut notes = Vec::new();
    let file_len = bytes.len() as u64;

    // --- /ByteRange geometry (Table 252 SI-T6; SI-D6) ---
    let nums: Vec<i64> = dict
        .get(b"ByteRange")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
        .map(|a| {
            a.iter()
                .map(|o| graph.resolve(o))
                .filter_map(Object::as_int)
                .collect()
        })
        .unwrap_or_default();
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut well_formed = nums.len() >= 2 && nums.len().is_multiple_of(2);
    for pair in nums.as_chunks::<2>().0 {
        if let [off, len] = pair
            && *off >= 0
            && *len >= 0
        {
            ranges.push((off.unsigned_abs(), len.unsigned_abs()));
        } else {
            well_formed = false;
        }
    }
    let mut prev_end = 0u64;
    for (off, len) in &ranges {
        if *off < prev_end || off.saturating_add(*len) > file_len {
            well_formed = false;
        }
        prev_end = off.saturating_add(*len);
    }
    let end = ranges
        .iter()
        .map(|(o, l)| o.saturating_add(*l))
        .max()
        .unwrap_or(0);
    let coverage = ByteRangeCoverage {
        field_name: None,
        pair_count: ranges.len(),
        covered: ranges.iter().map(|(_, l)| *l).sum(),
        file_len,
        uncovered_tail: file_len.saturating_sub(end),
        ranges: ranges.clone(),
        ranges_well_formed: well_formed,
    };

    let mut verdict = SignatureVerdict {
        field_name: None,
        sub_filter: sub_filter.clone(),
        integrity: Integrity::Unverifiable {
            reason: String::new(),
        },
        coverage,
        trust: Trust::NotChecked,
        signer_subject: None,
        signer_issuer: None,
        cert_not_before: None,
        cert_not_after: None,
        signing_time: None,
        name: text(graph, dict, b"Name"),
        date: text(graph, dict, b"M"),
        reason: text(graph, dict, b"Reason"),
        location: text(graph, dict, b"Location"),
        certification: docmdp_permission(graph, dict),
        notes: Vec::new(),
        revocation_sources: Vec::new(),
        revocation: Revocation::NotChecked,
    };
    let unverifiable = |reason: &str| Integrity::Unverifiable {
        reason: reason.to_string(),
    };

    if !well_formed {
        verdict.integrity = unverifiable(
            "the /ByteRange is malformed (not pairs, negative, overlapping, or past the end of the file)",
        );
        return verdict;
    }
    let sf = sub_filter.as_deref().unwrap_or("");
    // G10: the ETSI subfilters make whole-file coverage a `shall`.
    if sf.starts_with("ETSI.") && verdict.coverage.uncovered_tail > 0 {
        notes.push(format!(
            "an {sf} signature shall cover the whole file (ISO 32000-2 Table 255, ETSI EN 319 142-1 §6.3 k) and this one leaves {} byte(s) after its range — a later revision was appended",
            verdict.coverage.uncovered_tail
        ));
    }
    match sf {
        "adbe.pkcs7.detached" | "ETSI.CAdES.detached" | "adbe.pkcs7.sha1" => {}
        "adbe.x509.rsa_sha1" => {
            verdict.integrity = unverifiable(
                "the PKCS#1 subfilter adbe.x509.rsa_sha1 (Table 252 /Cert, §12.8.3.2) is not implemented",
            );
            return verdict;
        }
        "ETSI.RFC3161" => {}
        other => {
            verdict.integrity = unverifiable(&format!(
                "the /SubFilter {other:?} is not one pdfcer verifies (adbe.pkcs7.detached, ETSI.CAdES.detached, adbe.pkcs7.sha1, ETSI.RFC3161)"
            ));
            return verdict;
        }
    }

    // --- the gaps: exactly one is the /Contents token (G5–G8, SI-W3) ---
    //
    // Canonical is `[0 a b c]` with one gap. More pairs are conforming (G7)
    // but mean the digest skips something else — each extra gap is disclosed
    // with its extent, because the operator cannot see it and it changes
    // what "signed" means. A first pair not starting at 0 is a `should`
    // (G8) and is disclosed the same way.
    if let Some((first_off, _)) = ranges.first()
        && *first_off > 0
    {
        notes.push(format!(
            "the signed range starts at byte {first_off}, not 0 — the {first_off} byte(s) before it are not covered (ISO 32000-1 §12.8.1 recommends whole-file coverage)"
        ));
    }
    let mut contents_hole: Option<(usize, usize)> = None;
    for pair in ranges.windows(2) {
        let (Some((o1, l1)), Some((o2, _))) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let (gs, ge) = ((o1 + l1) as usize, *o2 as usize);
        let looks_like_contents = bytes
            .get(gs..ge)
            .is_some_and(|g| g.first() == Some(&b'<') && g.last() == Some(&b'>'));
        if looks_like_contents && contents_hole.is_none() {
            contents_hole = Some((gs, ge));
        } else {
            notes.push(format!(
                "the /ByteRange skips bytes {gs}..{ge} in addition to the /Contents hole — {} byte(s) inside the signed span are NOT covered by the signature (Table 252 permits this; §12.8.1 does not recommend it)",
                ge.saturating_sub(gs)
            ));
        }
    }
    let Some((hs, he)) = contents_hole else {
        verdict.integrity = unverifiable(
            "no gap in the /ByteRange is the /Contents hex string (no < > delimiters at any gap's edges, SI-W3)",
        );
        verdict.notes = notes;
        return verdict;
    };
    let Some(hole_bytes) = bytes.get(hs..he) else {
        verdict.integrity = unverifiable("the /ByteRange hole is outside the file");
        verdict.notes = notes;
        return verdict;
    };
    let mut der = Vec::with_capacity(hole_bytes.len() / 2);
    let mut nibble: Option<u8> = None;
    let inner = hole_bytes
        .get(1..hole_bytes.len().saturating_sub(1))
        .unwrap_or(&[]);
    for &b in inner {
        let v = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            b' ' | b'\n' | b'\r' | b'\t' | b'\x0C' | b'\0' => continue,
            _ => {
                verdict.integrity = unverifiable(
                    "the /ByteRange hole holds something other than a hex string (SI-W3)",
                );
                return verdict;
            }
        };
        match nibble.take() {
            None => nibble = Some(v),
            Some(hi) => der.push((hi << 4) | v),
        }
    }
    if let Some(hi) = nibble {
        der.push(hi << 4); // §7.3.4.3: a final odd digit is padded (SI-W5)
        notes.push("the /Contents hex string has an odd digit count; §7.3.4.3 pads it".into());
    }

    // --- the CMS object, by its own DER length (SI-W4, SI-A3) ---
    let Some((outer, trailing)) = pdfcer_pkix::asn1::read(&der) else {
        verdict.integrity = unverifiable("the /Contents is not a DER object");
        verdict.notes = notes;
        return verdict;
    };
    if trailing.iter().any(|&b| b != 0) {
        notes.push(
            "the /Contents padding after the CMS object is not all zeros (§12.8.3.3.2 says it shall be); tolerated"
                .into(),
        );
    }
    let Some(sd) = cms::parse_signed_data(outer.raw) else {
        verdict.integrity = unverifiable("the /Contents is not a CMS SignedData pdfcer can read");
        verdict.notes = notes;
        return verdict;
    };
    let Some(signer) = sd.signer.as_ref() else {
        verdict.integrity = unverifiable("the SignedData carries no SignerInfo");
        verdict.notes = notes;
        return verdict;
    };
    if sd.signer_count > 1 {
        notes.push(format!(
            "the SignedData carries {} signers; only the first is verified",
            sd.signer_count
        ));
    }
    if sd.version != 1 || signer.version != 1 {
        notes.push(format!(
            "CMS versions are SignedData {} / SignerInfo {} (RFC 5652 §5.1 expects 1/1 for this shape); not enforced",
            sd.version, signer.version
        ));
    }
    let doc_timestamp = sf == "ETSI.RFC3161";
    // A document time-stamp's only time is the TSA's genTime (§12.8.5).
    let tst = if doc_timestamp {
        sd.econtent.and_then(crate::tst_info::tst_imprint)
    } else {
        None
    };
    verdict.signing_time = signer
        .signing_time
        .clone()
        .or_else(|| tst.as_ref().map(|t| t.2.clone()));
    verdict.revocation_sources = revocation_sources(&sd);
    // The reference clock for certificate validity and revocation: the CMS
    // signingTime, else `/M`. PAdES forbids signingTime (ETSI EN 319 142-1
    // §6.3 Table 1), so a CAdES signature's only stated time is `/M`, which the
    // byte range covers. Both are the signer's claim.
    let reference_time = signer.signing_time.clone().or_else(|| {
        let t = verdict.date.as_deref().and_then(pdf_date_to_utc)?;
        if anchors.is_some() || dss.has_revocation() || !supplied.is_empty() {
            notes.push(format!(
                "clock: no CMS signingTime, so certificate validity and revocation are checked at the /M time the signature dictionary states ({t}) -- the signer's claim"
            ));
        }
        Some(t)
    });
    if let Some(signer_der) = sd.signer_certificate_der() {
        verdict.revocation = revocation_status(
            signer_der,
            &sd,
            dss,
            supplied,
            anchors,
            reference_time.as_deref(),
        );
    }

    // --- the signer's certificate (a claim) ---
    let Some(cert) = sd.signer_certificate() else {
        verdict.integrity = unverifiable(
            "the SignedData does not carry the signer's certificate (§12.8.3.3.1: it shall)",
        );
        verdict.notes = notes;
        return verdict;
    };
    verdict.signer_subject = Some(cert.subject.clone());
    verdict.signer_issuer = Some(cert.issuer.clone());
    verdict.cert_not_before = cert.not_before.clone();
    verdict.cert_not_after = cert.not_after.clone();

    // --- the digest algorithm (SI-W13: digestAlgorithm is authoritative) ---
    let Some(hash) = hash_for(&signer.digest_alg.oid) else {
        verdict.integrity = unverifiable(&format!(
            "the digest algorithm {} is not one pdfcer computes (SHA-1/256/384/512)",
            signer.digest_alg.oid
        ));
        verdict.notes = notes;
        return verdict;
    };
    if hash == Hash::Sha1 {
        notes.push(
            "the signature digest is SHA-1, which is no longer considered collision-resistant; ISO 32000-1 permits it"
                .into(),
        );
    }

    // --- D and the message digest (SI-W1, SI-W2) ---
    let mut data = Vec::with_capacity(coverage_len(&ranges));
    for (off, len) in &ranges {
        if let Some(part) = bytes.get(*off as usize..(*off + *len) as usize) {
            data.extend_from_slice(part);
        }
    }
    let Some(md_claimed) = signer.message_digest else {
        verdict.integrity = unverifiable(
            "the SignerInfo has no messageDigest signed attribute (RFC 5652 §5.4 requires one when attributes are signed)",
        );
        verdict.notes = notes;
        return verdict;
    };
    let md_actual = if doc_timestamp {
        // Table 255 `Contents`: the token's messageImprint SHALL be a hash
        // of the ByteRange bytes; the SignerInfo digests the TSTInfo.
        let (Some(inner), Some((imprint_hash, imprint, _))) = (sd.econtent, tst.as_ref()) else {
            verdict.integrity = unverifiable(
                "an ETSI.RFC3161 /Contents shall be a TimeStampToken carrying a TSTInfo, and this one's cannot be read",
            );
            verdict.notes = notes;
            return verdict;
        };
        if imprint_hash.digest(&data) != *imprint {
            verdict.integrity = Integrity::DigestMismatch;
            verdict.notes = notes;
            return verdict;
        }
        hash.digest(inner)
    } else if sf == "adbe.pkcs7.sha1" {
        let Some(inner) = sd.econtent else {
            verdict.integrity = unverifiable(
                "adbe.pkcs7.sha1 requires the SHA-1 of the byte range as encapsulated content, and none is present",
            );
            verdict.notes = notes;
            return verdict;
        };
        if inner != sha1(&data) {
            verdict.integrity = Integrity::DigestMismatch;
            verdict.notes = notes;
            return verdict;
        }
        hash.digest(inner)
    } else {
        if sd.econtent.is_some() {
            notes.push(
                "a detached subfilter carries encapsulated content, which §12.8.3.3.1 says it shall not; ignored"
                    .into(),
            );
        }
        hash.digest(&data)
    };
    if md_actual != md_claimed {
        verdict.integrity = Integrity::DigestMismatch;
        verdict.notes = notes;
        return verdict;
    }

    // --- content-type: id-data, or id-ct-TSTInfo for a token (RFC 5652 §5.6) ---
    let expected_content = if doc_timestamp {
        crate::tst_info::TST_INFO_OID
    } else {
        oid::DATA
    };
    if signer.content_type.as_deref() != Some(expected_content)
        || sd.content_type != expected_content
    {
        verdict.integrity = Integrity::SignatureInvalid;
        notes.push(
            "the content-type signed attribute or eContentType is not id-data (id-ct-TSTInfo for a document time-stamp; RFC 5652 §5.6 makes that a validity failure)"
                .into(),
        );
        verdict.notes = notes;
        return verdict;
    }

    // --- the signature over DER(SET OF signedAttrs) (SI-C2) ---
    let Some(signed_attrs) = signer.signed_attrs_der.as_deref() else {
        verdict.integrity = unverifiable("the SignerInfo has no signed attributes");
        verdict.notes = notes;
        return verdict;
    };
    let attrs_digest = hash.digest(signed_attrs);
    let (ok, alg_name) = match check_signature(
        &cert.key,
        &signer.signature_alg,
        hash,
        &attrs_digest,
        signer.signature,
        &mut notes,
    ) {
        Ok(pair) => pair,
        Err(reason) => {
            verdict.integrity = Integrity::Unverifiable { reason };
            verdict.notes = notes;
            return verdict;
        }
    };
    verdict.integrity = if ok {
        Integrity::Verified {
            digest_algorithm: hash.name(),
            signature_algorithm: alg_name,
        }
    } else {
        Integrity::SignatureInvalid
    };
    // Trust (Pass 10.3): only when the caller supplied anchors. Integrity above
    // is independent -- a valid signature by an untrusted signer is Verified +
    // Untrusted.
    if let Some(anchors) = anchors {
        verdict.trust = match sd.signer_certificate_der() {
            None => {
                notes.push(
                    "trust: the signer certificate is not embedded, so trust could not be evaluated"
                        .to_owned(),
                );
                Trust::SignerUnknown
            }
            Some(signer_der) => {
                // The signing time is the RFC 5280 reference clock: was the
                // chain valid WHEN the document was signed (Pass 10.5)?
                let now = reference_time.as_deref();
                match pdfcer_pkix::trust_chain::evaluate(signer_der, &sd.certificates, anchors, now)
                {
                    pdfcer_pkix::trust_chain::ChainVerdict::Trusted {
                        anchor_subject,
                        source,
                        checks,
                    } => {
                        let validity = if checks.validity_checked {
                            "validity dates were checked at the signing time"
                        } else {
                            "validity dates were NOT checked (no signing-time clock)"
                        };
                        notes.push(format!(
                            "trust: the signer chains by signature to a trusted anchor, and RFC 5280 CA/key-usage constraints held; {validity}. Revocation is reported separately, from CRLs and OCSP responses in the document or supplied; pdfcer-core fetches nothing."
                        ));
                        Trust::Trusted {
                            anchor_subject,
                            source,
                            validity_checked: checks.validity_checked,
                        }
                    }
                    pdfcer_pkix::trust_chain::ChainVerdict::Untrusted { reason } => {
                        Trust::Untrusted { reason }
                    }
                    pdfcer_pkix::trust_chain::ChainVerdict::SignerUnparseable => {
                        Trust::SignerUnknown
                    }
                }
            }
        };
    }
    verdict.notes = notes;
    verdict
}

fn coverage_len(ranges: &[(u64, u64)]) -> usize {
    ranges
        .iter()
        .map(|(_, l)| usize::try_from(*l).unwrap_or(0))
        .sum()
}

/// Verify `signature` over `attrs_digest` with `key` under `alg`.
/// `Ok((verified, algorithm name))`, or `Err(reason)` when the combination
/// is one pdfcer does not implement.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn check_signature(
    key: &PublicKey<'_>,
    alg: &cms::AlgId<'_>,
    hash: Hash,
    attrs_digest: &[u8],
    signature: &[u8],
    notes: &mut Vec<String>,
) -> Result<(bool, String), String> {
    match (key, alg.oid.as_str()) {
        (
            PublicKey::Rsa { n, e },
            oid::RSA_ENCRYPTION
            | oid::SHA1_WITH_RSA
            | oid::SHA256_WITH_RSA
            | oid::SHA384_WITH_RSA
            | oid::SHA512_WITH_RSA,
        ) => {
            // SI-W13: a shaNWithRSA identifier that disagrees with
            // digestAlgorithm is disclosed; digestAlgorithm wins.
            let named = match alg.oid.as_str() {
                oid::SHA1_WITH_RSA => Some(Hash::Sha1),
                oid::SHA256_WITH_RSA => Some(Hash::Sha256),
                oid::SHA384_WITH_RSA => Some(Hash::Sha384),
                oid::SHA512_WITH_RSA => Some(Hash::Sha512),
                _ => None,
            };
            if let Some(nh) = named
                && nh != hash
            {
                notes.push(format!(
                    "signatureAlgorithm names {} but digestAlgorithm is {}; RFC 3370 §3.2 makes digestAlgorithm authoritative",
                    nh.name(),
                    hash.name()
                ));
            }
            let rsa = RsaPublicKey {
                n: Uint::from_be_bytes(n),
                e: Uint::from_be_bytes(e),
            };
            let bits = rsa.n.bits();
            Ok((
                rsa.verify_pkcs1v15(hash, attrs_digest, signature),
                format!("RSA PKCS#1 v1.5, {bits}-bit"),
            ))
        }
        (PublicKey::Rsa { n, e }, oid::RSASSA_PSS) => {
            let (pss_hash, mgf_hash, salt_len) = pss_params(alg)?;
            if pss_hash != hash {
                return Err(format!(
                    "RSASSA-PSS hashAlgorithm {} disagrees with digestAlgorithm {}",
                    pss_hash.name(),
                    hash.name()
                ));
            }
            let rsa = RsaPublicKey {
                n: Uint::from_be_bytes(n),
                e: Uint::from_be_bytes(e),
            };
            let bits = rsa.n.bits();
            Ok((
                rsa.verify_pss(hash, mgf_hash, salt_len, attrs_digest, signature),
                format!(
                    "RSASSA-PSS ({}, MGF1-{}, salt {salt_len}), {bits}-bit",
                    hash.name(),
                    mgf_hash.name()
                ),
            ))
        }
        (
            PublicKey::Ec { curve_oid, point },
            oid::ECDSA_SHA1 | oid::ECDSA_SHA256 | oid::ECDSA_SHA384 | oid::ECDSA_SHA512,
        ) => {
            let Some(curve) = Curve::from_oid(curve_oid) else {
                return Err(format!(
                    "the certificate's curve {curve_oid} is not one pdfcer verifies (P-256, P-384)"
                ));
            };
            let Some(key) = EcPublicKey::from_sec1(curve, point) else {
                return Err(
                    "the certificate's EC public key is not an uncompressed point on its curve"
                        .into(),
                );
            };
            // ECDSA-Sig-Value ::= SEQUENCE { r INTEGER, s INTEGER } (RFC 5480 §2.2)
            let (seq, _) = pdfcer_pkix::asn1::expect(signature, pdfcer_pkix::asn1::SEQUENCE)
                .ok_or_else(|| "the ECDSA signature value is not a DER SEQUENCE".to_string())?;
            let parts = pdfcer_pkix::asn1::children(seq).unwrap_or_default();
            let (Some(r), Some(s)) = (
                parts
                    .first()
                    .and_then(|t| pdfcer_pkix::asn1::integer_bytes(*t)),
                parts
                    .get(1)
                    .and_then(|t| pdfcer_pkix::asn1::integer_bytes(*t)),
            ) else {
                return Err("the ECDSA signature value does not hold two INTEGERs".into());
            };
            Ok((
                key.verify(attrs_digest, r, s),
                format!("ECDSA {}", curve.name()),
            ))
        }
        (PublicKey::Other(k), _) => Err(format!(
            "the certificate's key algorithm {k} is not one pdfcer verifies (RSA, EC)"
        )),
        (_, other) => Err(format!(
            "the signature algorithm {other} is not one pdfcer verifies"
        )),
    }
}

/// A PDF date (ISO 32000-1 §7.9.4, `D:YYYYMMDDHHmmSSOHH'mm`) as UTC
/// `YYYY-MM-DDTHH:MM:SSZ`, the form RFC 5280 times are compared in. `None`
/// when malformed, or when it states no UT relationship (§7.9.4: then
/// unknown), since a clock off by hours can flip a revocation's side.
fn pdf_date_to_utc(date: &str) -> Option<String> {
    const DEFAULTS: &str = "0101000000";
    let s = date.strip_prefix("D:").unwrap_or(date);
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if !(4..=14).contains(&digits) || digits % 2 != 0 {
        return None;
    }
    let full = format!("{}{}", &s[..digits], &DEFAULTS[digits - 4..]);
    let n = |r: std::ops::Range<usize>| full[r].parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (h, mi, se) = (n(8..10)?, n(10..12)?, n(12..14)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 59 {
        return None;
    }
    let rest = &s[digits..];
    let offset_minutes = match rest.as_bytes().first()? {
        b'Z' => 0,
        sign @ (b'+' | b'-') => {
            let tz: String = rest[1..].chars().filter(char::is_ascii_digit).collect();
            let oh = tz.get(0..2)?.parse::<i64>().ok()?;
            let om = tz.get(2..4).map_or(Some(0), |m| m.parse::<i64>().ok())?;
            if oh > 23 || om > 59 {
                return None;
            }
            if *sign == b'+' {
                oh * 60 + om
            } else {
                -(oh * 60 + om)
            }
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset_minutes * 60;
    let (days, sod) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, mo, d) = civil_from_days(days);
    Some(format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        sod % 3600 / 60,
        sod % 60
    ))
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's
/// algorithm).
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The inverse of [`days_from_civil`].
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

#[cfg(test)]
mod pdf_date_tests {
    use super::pdf_date_to_utc;

    #[test]
    fn a_pdf_date_converts_to_utc() {
        let c = |s| pdf_date_to_utc(s);
        assert_eq!(
            c("D:20260930000000Z").as_deref(),
            Some("2026-09-30T00:00:00Z")
        );
        assert_eq!(
            c("D:20260930013000+02'00'").as_deref(),
            Some("2026-09-29T23:30:00Z")
        );
        assert_eq!(
            c("D:20261231220000-05'30").as_deref(),
            Some("2027-01-01T03:30:00Z")
        );
        assert_eq!(c("D:20240229Z").as_deref(), Some("2024-02-29T00:00:00Z"));
        assert_eq!(c("D:2026Z").as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(c("D:20260930000000"), None, "no UT relationship");
        assert_eq!(c("D:20261330000000Z"), None);
        assert_eq!(c("D:202Z"), None);
        assert_eq!(c("garbage"), None);
    }
}
