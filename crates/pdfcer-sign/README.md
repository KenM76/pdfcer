# pdfcer-sign

The signature reader for pdfcer (ISO 32000-1 §12.8, ETSI EN 319 142): which
fields carry signatures, what each `/ByteRange` covers, CMS signature
verification, certificate-chain and revocation status, and RFC 3161
timestamp tokens. Applying a signature is a `pdfcer-core` edit-session
command built on this crate; `pdfcer-core` re-exports `signature` and
`signature_verify` at their old paths.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
