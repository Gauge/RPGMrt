//! Shared text identity and Unicode letter classification.

use sha2::{Digest, Sha256};

/// SHA-256 hex of the UTF-8 source string — the cache key.
pub fn text_key(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(crate) fn has_letter(s: &str) -> bool {
    s.chars().any(|c| c.is_alphabetic())
}

/// Whether prose passes the supported engine's text filter.
pub fn is_translatable(text: &str) -> bool {
    crate::engine::is_translatable(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_key_is_the_hex_digest_of_the_source() {
        assert_eq!(
            text_key("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
