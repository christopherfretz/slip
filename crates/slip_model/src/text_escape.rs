//! Byte strings embedded in the line-oriented command output.

use std::fmt::Write as _;

/// The spelling in `spec/verify.md` §7.1. Invalid UTF-8, ASCII and C1
/// control characters, and backslashes are written byte by byte as `\xNN`.
/// Other UTF-8 characters appear as themselves.
pub fn escape(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c.is_control() || c == '\\' {
                let mut buf = [0; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    let _ = write!(out, "\\x{b:02x}");
                }
            } else {
                out.push(c);
            }
        }
        for b in chunk.invalid() {
            let _ = write!(out, "\\x{b:02x}");
        }
    }
    out
}

/// Reads a byte string in the spelling produced by [`escape`].
pub fn unescape(encoded: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(encoded.len());
    let mut rest = encoded;
    while let Some((&byte, tail)) = rest.split_first() {
        if byte != b'\\' {
            out.push(byte);
            rest = tail;
            continue;
        }
        let [b'x', hi, lo, tail @ ..] = tail else {
            return Err("expected a backslash followed by x and two hexadecimal digits");
        };
        let (Some(hi), Some(lo)) = (hex(*hi), hex(*lo)) else {
            return Err("expected two lowercase hexadecimal digits after the escape prefix");
        };
        out.push((hi << 4) | lo);
        rest = tail;
    }
    if escape(&out).as_bytes() != encoded {
        return Err("text does not use the command output escape spelling");
    }
    Ok(out)
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{escape, unescape};

    #[test]
    fn text_escape_round_trips_control_and_non_utf8_bytes() {
        for (original, encoded) in [
            (b"/a/b c.cpp".as_slice(), "/a/b c.cpp"),
            (b"a\nverdict verified", "a\\x0averdict verified"),
            (b"a\\b", "a\\x5cb"),
            (b"\x7f\xff", "\\x7f\\xff"),
            ("\u{85}é".as_bytes(), "\\xc2\\x85é"),
            (b"\\x0a", "\\x5cx0a"),
        ] {
            assert_eq!(escape(original), encoded);
            assert_eq!(unescape(encoded.as_bytes()).unwrap(), original);
        }
        let all_bytes: Vec<u8> = (0..=u8::MAX).collect();
        assert_eq!(unescape(escape(&all_bytes).as_bytes()).unwrap(), all_bytes);
    }

    #[test]
    fn text_unescape_rejects_malformed_and_noncanonical_spellings() {
        for encoded in
            [b"\\".as_slice(), b"\\z0a", b"\\x0", b"\\x0G", b"\\x5C", b"\\x61", b"\n", b"\xff"]
        {
            assert!(unescape(encoded).is_err(), "{encoded:?}");
        }
    }
}
