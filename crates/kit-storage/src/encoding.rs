//! RFC 3986 percent-encoding and decoding helpers for storage URLs.

use kit_core::storage::StorageError;

/// Percent-encodes `value` per RFC 3986, keeping `/` when `keep_slash` is `true`.
///
/// Only the unreserved characters (`A-Z`, `a-z`, `0-9`, `-`, `.`, `_`, `~`) pass through.
/// Everything else, including spaces and non-ASCII bytes, becomes uppercase `%XX`; a space is
/// always `%20`, never `+`.
#[must_use]
pub fn percent_encode(value: &str, keep_slash: bool) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        let plain = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && *byte == b'/');
        if plain {
            encoded.push(char::from(*byte));
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

/// Decodes an RFC 3986 percent-encoded string.
///
/// `+` is kept literally (it is not a space in RFC 3986). A malformed `%` escape or invalid UTF-8
/// is rejected.
///
/// # Errors
///
/// Returns [`StorageError::InvalidPath`] when an escape is incomplete, not hexadecimal, or the
/// decoded bytes aren't valid UTF-8.
pub fn percent_decode(input: &str) -> Result<String, StorageError> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(invalid_escape(input));
            }
            let Some(high) = hex_value(bytes[index + 1]) else {
                return Err(invalid_escape(input));
            };
            let Some(low) = hex_value(bytes[index + 2]) else {
                return Err(invalid_escape(input));
            };
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| {
        StorageError::invalid_path(input, "percent-decoded value is not valid UTF-8")
    })
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn invalid_escape(input: &str) -> StorageError {
    StorageError::invalid_path(input, "malformed percent-encoding")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encode_is_rfc3986_uppercase_and_space_is_percent_twenty() {
        assert_eq!(percent_encode("a b+c/d~-._", true), "a%20b%2Bc/d~-._");
        assert_eq!(percent_encode("a b+c/d~-._", false), "a%20b%2Bc%2Fd~-._");
        assert_eq!(percent_encode("caf\u{e9}", false), "caf%C3%A9");
    }

    #[test]
    fn percent_decode_roundtrips_and_rejects_malformed() {
        let encoded = percent_encode("a b+c/d~-._\u{e9}", false);
        assert_eq!(percent_decode(&encoded).expect("decode"), "a b+c/d~-._\u{e9}");
        assert_eq!(percent_decode("a+b").expect("decode plus"), "a+b");
        assert!(percent_decode("%2").is_err());
        assert!(percent_decode("%ZZ").is_err());
        assert!(percent_decode("%FF").is_err());
    }
}
