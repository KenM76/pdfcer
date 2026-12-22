//! Settings constructors and error messages never panic.

use pdfcer_encrypt::{EncryptError, EncryptionSettings};

#[test]
fn new_settings_grant_everything_and_flag_non_ascii() {
    let plain = EncryptionSettings::new(b"user".to_vec(), b"owner".to_vec());
    assert!(plain.encrypt_metadata);
    assert!(!plain.permissions.is_empty());
    assert!(!plain.has_non_ascii_password());
    let accented = EncryptionSettings::new("caf\u{e9}".as_bytes().to_vec(), Vec::new());
    assert!(accented.has_non_ascii_password());
}

#[test]
fn error_messages_are_non_empty() {
    for e in [
        EncryptError::AlreadyEncrypted,
        EncryptError::NotEncrypted,
        EncryptError::SignedDocument,
        EncryptError::RedactionPending,
    ] {
        assert!(!e.to_string().is_empty());
    }
}
