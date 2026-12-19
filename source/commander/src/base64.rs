//! Standard base64 with padding, for the bytes of a file part.

use serde::{Deserialize, Serialize};

/// The alphabet of standard base64.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes written as base64 text; it serializes as a plain string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Base64Text(String);

impl Base64Text {
    /// Encodes `bytes` with padding.
    pub fn encode(bytes: &[u8]) -> Base64Text {
        let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let first = chunk[0] as u32;
            let second = chunk.get(1).copied().unwrap_or(0) as u32;
            let third = chunk.get(2).copied().unwrap_or(0) as u32;
            let group = (first << 16) | (second << 8) | third;
            let sextet = |shift: u32| ALPHABET[((group >> shift) & 63) as usize] as char;
            text.push(sextet(18));
            text.push(sextet(12));
            text.push(if chunk.len() > 1 { sextet(6) } else { '=' });
            text.push(if chunk.len() > 2 { sextet(0) } else { '=' });
        }
        Base64Text(text)
    }

    /// The encoded text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes padded standard base64, to check `encode` independently.
    fn decode(text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for chunk in text.as_bytes().chunks(4) {
            let mut group = 0u32;
            let mut sextets = 0;
            for &character in chunk {
                if character == b'=' {
                    group <<= 6;
                } else {
                    let value = ALPHABET
                        .iter()
                        .position(|&entry| entry == character)
                        .unwrap();
                    group = (group << 6) | value as u32;
                    sextets += 1;
                }
            }
            for index in 0..sextets - 1 {
                bytes.push((group >> (16 - 8 * index)) as u8);
            }
        }
        bytes
    }

    #[test]
    fn known_vectors() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in cases {
            assert_eq!(Base64Text::encode(plain.as_bytes()).as_str(), encoded);
        }
    }
    #[test]
    fn every_byte_value_round_trips() {
        let bytes: Vec<u8> = (0..=255).collect();
        let encoded = Base64Text::encode(&bytes);
        assert_eq!(decode(encoded.as_str()), bytes);
    }
    #[test]
    fn serializes_as_a_plain_string() {
        let text = serde_json::to_string(&Base64Text::encode(b"foo")).unwrap();
        assert_eq!(text, "\"Zm9v\"");
    }
}
