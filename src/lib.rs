//! RFC 2045 Quoted-Printable decoder.
//!
//! This crate decodes the quoted-printable transfer encoding defined in
//! RFC 2045 section 6.7. The decoder is byte-oriented: input is `&[u8]` and
//! output is `Vec<u8>`, because quoted-printable bodies can contain arbitrary
//! octets (including NUL) that are not valid UTF-8.
//!
//! Two decoding styles are provided:
//!
//! * [`decode`] removes soft line breaks (`=` at end of line) and expands
//!   `=XX` hex escapes. It leaves hard line breaks alone.
//! * [`decode_to_text`] additionally normalises line breaks to `\n` and
//!   drops the trailing newline that terminates the body, which is what most
//!   callers actually want when reading an email body.
//!
//! Malformed input is not rejected. A `=` that is not followed by two hex
//! digits is emitted literally, which matches the leniency recommended by
//! RFC 2045 for the common case of data produced by buggy encoders.

/// Errors that can be produced by [`decode_strict`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// A `=` was followed by something other than two hexadecimal digits.
    InvalidEscape { position: usize },
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::InvalidEscape { position } => {
                write!(f, "invalid quoted-printable escape at byte {}", position)
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Convert a single ASCII hex digit to its value.
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

/// Returns true when `b` is one of the bytes that quoted-printable treats as
/// a line break. RFC 2045 specifies CRLF, but bare LF and bare CR are common
/// enough in the wild that we accept all three.
fn is_line_break(b: u8) -> bool {
    b == b'\r' || b == b'\n'
}

/// Decode a quoted-printable body, preserving hard line breaks as they appear
/// in the input.
///
/// Soft line breaks (`=` immediately before a line break) are removed
/// entirely. `=XX` sequences are replaced by the corresponding octet. Any
/// other `=` is emitted verbatim, including a `=` at the very end of the
/// input with no following byte.
///
/// ```
/// use rfc_2045_quoted_printable_lib::decode;
/// assert_eq!(decode(b"hello=20world"), b"hello world");
/// assert_eq!(decode(b"soft=\r\nbreak"), b"softbreak");
/// ```
pub fn decode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let b = input[i];
        if b != b'=' {
            out.push(b);
            i += 1;
            continue;
        }
        // `=` with nothing after it: emit it literally.
        if i + 1 >= input.len() {
            out.push(b'=');
            i += 1;
            continue;
        }
        let next = input[i + 1];
        // Soft line break: `=` followed by CR, LF, or CRLF.
        if next == b'\r' {
            i += 2;
            if i < input.len() && input[i] == b'\n' {
                i += 1;
            }
            continue;
        }
        if next == b'\n' {
            i += 2;
            continue;
        }
        // Hex escape `=XX`.
        if i + 2 < input.len() {
            if let (Some(hi), Some(lo)) = (hex_val(next), hex_val(input[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        // Not a valid escape: emit the `=` literally and move on.
        out.push(b'=');
        i += 1;
    }
    out
}

/// Decode a quoted-printable body and normalise it to text.
///
/// In addition to what [`decode`] does, this function:
///
/// * converts every hard line break (`CRLF`, `CR`, or `LF`) to a single `\n`;
/// * removes the single trailing `\n` that terminates the body, if present.
///
/// The trailing-newline removal is the one place where this crate makes a
/// judgement call. RFC 2045 does not say that a body must end with a line
/// break, but in practice almost every encoder adds one, and callers that
/// compare bodies usually do not want it. Removing it here keeps the common
/// case simple. Callers that need the exact bytes should use [`decode`].
///
/// ```
/// use rfc_2045_quoted_printable_lib::decode_to_text;
/// assert_eq!(decode_to_text(b"a=\r\nb\r\n"), b"ab");
/// ```
pub fn decode_to_text(input: &[u8]) -> Vec<u8> {
    let raw = decode(input);
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let b = raw[i];
        if b == b'\r' {
            out.push(b'\n');
            i += 1;
            if i < raw.len() && raw[i] == b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'\n' {
            out.push(b'\n');
            i += 1;
            continue;
        }
        out.push(b);
        i += 1;
    }
    if out.last() == Some(&b'\n') {
        out.pop();
    }
    out
}

/// Like [`decode`], but returns an error on the first malformed `=XX` escape.
///
/// A bare `=` at the end of input is still accepted, because that is how a
/// truncated body can legitimately appear. Only a `=` followed by a non-hex
/// byte, or by a single hex byte at the end of input, is rejected.
pub fn decode_strict(input: &[u8]) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let b = input[i];
        if b != b'=' {
            out.push(b);
            i += 1;
            continue;
        }
        if i + 1 >= input.len() {
            out.push(b'=');
            i += 1;
            continue;
        }
        let next = input[i + 1];
        if next == b'\r' {
            i += 2;
            if i < input.len() && input[i] == b'\n' {
                i += 1;
            }
            continue;
        }
        if next == b'\n' {
            i += 2;
            continue;
        }
        if i + 2 >= input.len() {
            return Err(DecodeError::InvalidEscape { position: i });
        }
        match (hex_val(next), hex_val(input[i + 2])) {
            (Some(hi), Some(lo)) => {
                out.push((hi << 4) | lo);
                i += 3;
            }
            _ => return Err(DecodeError::InvalidEscape { position: i }),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(decode(b"hello world"), b"hello world");
    }

    #[test]
    fn hex_escape_is_decoded() {
        assert_eq!(decode(b"=48=65=6C=6C=6F"), b"Hello");
    }

    #[test]
    fn lowercase_hex_is_accepted() {
        assert_eq!(decode(b"=c3=a9"), vec![0xC3, 0xA9]);
    }

    #[test]
    fn soft_break_crlf_is_removed() {
        assert_eq!(decode(b"soft=\r\nbreak"), b"softbreak");
    }

    #[test]
    fn soft_break_lf_is_removed() {
        assert_eq!(decode(b"a=\nb"), b"ab");
    }

    #[test]
    fn soft_break_cr_is_removed() {
        assert_eq!(decode(b"a=\rb"), b"ab");
    }

    #[test]
    fn hard_break_is_preserved_by_decode() {
        assert_eq!(decode(b"line1\r\nline2"), b"line1\r\nline2");
    }

    #[test]
    fn trailing_equals_is_literal() {
        assert_eq!(decode(b"abc="), b"abc=");
    }

    #[test]
    fn invalid_escape_is_literal() {
        // `=ZZ` is not a hex escape, so the `=` is emitted and decoding
        // continues from the following byte.
        assert_eq!(decode(b"a=ZZb"), b"a=ZZb");
    }

    #[test]
    fn escape_at_end_of_input_without_second_hex_digit() {
        // `=A` has only one hex digit and no room for a second: literal.
        assert_eq!(decode(b"x=A"), b"x=A");
    }

    #[test]
    fn empty_input_produces_empty_output() {
        assert_eq!(decode(b""), Vec::<u8>::new());
    }

    #[test]
    fn nul_byte_round_trips() {
        assert_eq!(decode(b"=00"), vec![0u8]);
    }

    #[test]
    fn decode_to_text_normalises_crlf() {
        assert_eq!(decode_to_text(b"a\r\nb\r\n"), b"a\nb");
    }

    #[test]
    fn decode_to_text_normalises_bare_cr() {
        assert_eq!(decode_to_text(b"a\rb"), b"a\nb");
    }

    #[test]
    fn decode_to_text_removes_single_trailing_newline() {
        assert_eq!(decode_to_text(b"a\n"), b"a");
    }

    #[test]
    fn decode_to_text_keeps_internal_newlines() {
        assert_eq!(decode_to_text(b"a\n\nb\n"), b"a\n\nb");
    }

    #[test]
    fn decode_to_text_without_trailing_newline_is_unchanged() {
        assert_eq!(decode_to_text(b"abc"), b"abc");
    }

    #[test]
    fn decode_to_text_handles_soft_break_then_hard_break() {
        // The soft break disappears, leaving a single hard break.
        assert_eq!(decode_to_text(b"a=\r\n\r\nb\r\n"), b"a\nb");
    }

    #[test]
    fn strict_accepts_valid_input() {
        assert_eq!(decode_strict(b"=41=\r\nB").unwrap(), b"AB");
    }

    #[test]
    fn strict_rejects_bad_hex() {
        let err = decode_strict(b"a=Z1b").unwrap_err();
        assert_eq!(err, DecodeError::InvalidEscape { position: 1 });
    }

    #[test]
    fn strict_rejects_truncated_escape() {
        let err = decode_strict(b"a=4").unwrap_err();
        assert_eq!(err, DecodeError::InvalidEscape { position: 1 });
    }

    #[test]
    fn strict_allows_trailing_equals() {
        assert_eq!(decode_strict(b"abc=").unwrap(), b"abc=");
    }
}
