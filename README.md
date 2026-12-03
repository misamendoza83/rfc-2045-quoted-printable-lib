# rfc-2045-quoted-printable-lib

Decodes quoted-printable-encoded email bodies, handling soft line breaks and hex-escaped bytes per the MIME standard.

```rust
use rfc_2045_quoted_printable_lib::{decode, decode_to_text, decode_strict};

// Raw byte-level decoding. Hard line breaks are preserved as-is.
assert_eq!(decode(b"hello=20world"), b"hello world");
assert_eq!(decode(b"soft=\r\nbreak"), b"softbreak");

// Text-level decoding: line breaks normalised to \n, trailing newline dropped.
assert_eq!(decode_to_text(b"a=\r\nb\r\n"), b"ab");

// Strict mode rejects malformed escapes instead of passing them through.
assert!(decode_strict(b"a=Z1").is_err());
```

## Why this exists

Quoted-printable is a byte encoding, not a text encoding. A body may contain
NUL, `0x80`-`0xFF`, and arbitrary control bytes, so decoding into a `String`
loses information and can fail outright. This crate therefore works on
`&[u8]` and returns `Vec<u8>`, and leaves the decision of how to interpret
the resulting bytes to the caller.

The trade-off is that there is no lenient/strict split inside `decode`:
malformed escapes are emitted literally, which is what most real-world
mailers do and what keeps a single corrupt byte from destroying the whole
body. Callers who want a hard failure should use `decode_strict`.

## The awkward edge

`decode_to_text` removes a single trailing newline. RFC 2045 does not require
a body to end with a line break, but nearly every encoder adds one, and
callers comparing bodies almost never want it. If you need the exact bytes,
use `decode` and normalise line endings yourself.

A bare `=` at the end of input is treated as a literal `=` rather than a
truncated escape, because a body cut off mid-transfer is a real possibility
and silently dropping the byte would be worse.

## API

- `decode(&[u8]) -> Vec<u8>`
- `decode_to_text(&[u8]) -> Vec<u8>`
- `decode_strict(&[u8]) -> Result<Vec<u8>, DecodeError>`
- `DecodeError` (variants: `InvalidEscape { position: usize }`)
