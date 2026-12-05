//! A small lexer of Rust source for the textual lints: identifiers and
//! punctuation with their lines, comments and literals left out.
//!
//! It is not a full Rust lexer. It knows what it must to skip text that is
//! not code: line and (nested) block comments, string literals (`"…"`,
//! `b"…"`, `c"…"`, raw `r#"…"#` in every form), character and byte
//! literals, and tells a character literal from a lifetime. Everything
//! else is an identifier (a run of `_` and alphanumerics, keywords and
//! numbers included) or one punctuation character, except `::`, which is
//! one token.

/// One token and its 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token<'a> {
    pub text: &'a str,
    pub line: usize,
}

/// The tokens of `src`, in order.
pub fn tokens(src: &str) -> Vec<Token<'_>> {
    lex(src, false, None)
}

/// [`tokens`], with each string literal (`"…"`, `b"…"`, `c"…"`, raw) kept as
/// one token: its whole text, prefix and quotes included, on the line it
/// starts on. Character literals are still left out.
pub fn tokens_with_strings(src: &str) -> Vec<Token<'_>> {
    lex(src, true, None)
}

/// Retain strings and report standalone line comments separately from code.
pub fn tokens_with_line_comments<'a>(
    src: &'a str,
    comments: &mut Vec<Token<'a>>,
) -> Vec<Token<'a>> {
    lex(src, true, Some(comments))
}

/// Compare a Rust string token with a named ASCII source without allocating its value.
pub fn literal_eq(token: &str, expected: &str) -> bool {
    if token.len() < expected.len() + 2 {
        return false;
    }
    let Some((prefix, rest)) = token.split_once('"') else { return false };
    let Some((body, suffix)) = rest.rsplit_once('"') else { return false };
    let prefix = prefix.strip_prefix(['b', 'c']).unwrap_or(prefix);
    if let Some(hashes) = prefix.strip_prefix('r') {
        return hashes == suffix && hashes.bytes().all(|b| b == b'#') && body == expected;
    }
    prefix.is_empty() && suffix.is_empty() && (body == expected || cooked_eq(body, expected))
}

fn cooked_eq(body: &str, expected: &str) -> bool {
    if !body.as_bytes().contains(&b'\\') {
        return false;
    }
    let mut input = body.bytes().peekable();
    let mut expected = expected.bytes();
    while let Some(ch) = input.next() {
        if ch == b'\\' && matches!(input.peek().copied(), Some(b'\n' | b'\r')) {
            if input.next() == Some(b'\r') && input.next() != Some(b'\n') {
                return false;
            }
            while input.next_if(u8::is_ascii_whitespace).is_some() {}
            continue;
        }
        let decoded = if ch == b'\\' { escape_byte(&mut input) } else { Some(ch) };
        if decoded.is_none() || decoded != expected.next() {
            return false;
        }
    }
    expected.next().is_none()
}

fn escape_byte(input: &mut impl Iterator<Item = u8>) -> Option<u8> {
    let escape = input.next()?;
    match escape {
        b'\\' | b'"' | b'\'' => Some(escape),
        b'n' => Some(b'\n'),
        b'r' => Some(b'\r'),
        b't' => Some(b'\t'),
        b'0' => Some(0),
        b'x' => Some(16 * hex(input.next()?)? + hex(input.next()?)?),
        b'u' if input.next() == Some(b'{') => {
            let mut value = hex(input.next()?)?;
            let mut digits = 1;
            for ch in input.by_ref() {
                match ch {
                    b'}' => return Some(value),
                    b'_' => {}
                    _ if digits < 6 => {
                        value = value.checked_mul(16)?.checked_add(hex(ch)?)?;
                        digits += 1;
                    }
                    _ => return None,
                }
            }
            None
        }
        _ => None,
    }
}

fn hex(ch: u8) -> Option<u8> {
    match ch {
        b'0'..=b'9' => Some(ch - b'0'),
        b'a'..=b'f' => Some(ch - b'a' + 10),
        b'A'..=b'F' => Some(ch - b'A' + 10),
        _ => None,
    }
}

fn lex<'a>(
    src: &'a str,
    retain_strings: bool,
    mut comments: Option<&mut Vec<Token<'a>>>,
) -> Vec<Token<'a>> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let ident = |c: u8| c == b'_' || c.is_ascii_alphanumeric() || c >= 0x80;
    while i < b.len() {
        let c = b[i];
        match c {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let start = i;
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                if let Some(comments) = &mut comments
                    && src[..start]
                        .rsplit('\n')
                        .next()
                        .is_some_and(|before| before.trim().is_empty())
                {
                    comments.push(Token { text: &src[start..i], line });
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let mut depth = 0usize;
                while i < b.len() {
                    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                        depth += 1;
                        i += 2;
                    } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if b[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            b'"' => {
                let (start, token_line) = (i, line);
                i = skip_string(b, i + 1, &mut line);
                if retain_strings {
                    out.push(Token { text: &src[start..i], line: token_line });
                }
            }
            b'\'' => i = skip_quote(b, i, &mut line),
            b':' if b.get(i + 1) == Some(&b':') => {
                out.push(Token { text: &src[i..i + 2], line });
                i += 2;
            }
            c if ident(c) => {
                let start = i;
                let token_line = line;
                while i < b.len() && ident(b[i]) {
                    i += 1;
                }
                let word = &src[start..i];
                // A literal prefix: `b"`, `c"`, `r"`, `r#"`, `br#"`, `b'`.
                let raw = matches!(word, "r" | "br" | "cr");
                let next = b.get(i).copied();
                if raw && matches!(next, Some(b'"' | b'#')) && raw_start(b, i) {
                    i = skip_raw(b, i, &mut line);
                    if retain_strings {
                        out.push(Token { text: &src[start..i], line: token_line });
                    }
                } else if matches!(word, "b" | "c") && next == Some(b'"') {
                    i = skip_string(b, i + 1, &mut line);
                    if retain_strings {
                        out.push(Token { text: &src[start..i], line: token_line });
                    }
                } else if word == "b" && next == Some(b'\'') {
                    i = skip_quote(b, i, &mut line);
                } else {
                    out.push(Token { text: word, line });
                }
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                // One character (a whole UTF-8 sequence).
                let len = src[i..].chars().next().map_or(1, char::len_utf8);
                out.push(Token { text: &src[i..i + len], line });
                i += len;
            }
        }
    }
    out
}

/// After the opening `"` at `i - 1`: the index after the closing one.
fn skip_string(b: &[u8], mut i: usize, line: &mut usize) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => {
                if b.get(i + 1) == Some(&b'\n') {
                    *line += 1;
                }
                i += 2;
            }
            b'"' => return i + 1,
            b'\n' => {
                *line += 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// Whether `#…#"` or `"` starts at `i` (a raw string after its `r`).
fn raw_start(b: &[u8], mut i: usize) -> bool {
    while b.get(i) == Some(&b'#') {
        i += 1;
    }
    b.get(i) == Some(&b'"')
}

/// At the `#`s or `"` after `r`: the index after the raw string.
fn skip_raw(b: &[u8], mut i: usize, line: &mut usize) -> usize {
    let mut hashes = 0;
    while b.get(i) == Some(&b'#') {
        hashes += 1;
        i += 1;
    }
    i += 1; // the opening quote
    while i < b.len() {
        if b[i] == b'"' && b[i + 1..].iter().take(hashes).filter(|&&c| c == b'#').count() == hashes
        {
            return i + 1 + hashes;
        }
        if b[i] == b'\n' {
            *line += 1;
        }
        i += 1;
    }
    b.len()
}

/// At a `'`: a character literal is skipped whole; of a lifetime or label
/// (`'a`, `'static`) only the quote, the name then lexed as an identifier.
fn skip_quote(b: &[u8], i: usize, line: &mut usize) -> usize {
    match b.get(i + 1) {
        Some(b'\\') => {
            // `'\n'`, `'\''`, `'\u{…}'`: to the closing quote.
            let mut j = i + 3;
            while j < b.len() && b[j] != b'\'' && b[j] != b'\n' {
                j += 1;
            }
            j + 1
        }
        Some(&c) => {
            // One character, then a quote: a literal. Else a lifetime.
            let len = std::str::from_utf8(&b[i + 1..])
                .ok()
                .and_then(|s| s.chars().next())
                .map_or(1, char::len_utf8);
            if b.get(i + 1 + len) == Some(&b'\'') {
                if c == b'\n' {
                    *line += 1;
                }
                i + 2 + len
            } else {
                i + 1
            }
        }
        None => i + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(src: &str) -> Vec<&str> {
        tokens(src).into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn skips_comments_and_literals() {
        assert_eq!(texts("a::b // c::d\n/* e /* f */ g */ h"), ["a", "::", "b", "h"]);
        assert_eq!(
            texts(r#"x("a::b\" c", b"d", c"e", 'f', b'g', '\'', '"')"#),
            ["x", "(", ",", ",", ",", ",", ",", ",", ")"]
        );
        assert_eq!(texts("r#\"a \" b\"# r\"c\" br##\"d\"## y"), ["y"]);
        assert_eq!(
            texts("fn f<'a>(x: &'a str) -> &'static str"),
            [
                "fn", "f", "<", "a", ">", "(", "x", ":", "&", "a", "str", ")", "-", ">", "&",
                "static", "str"
            ]
        );
        assert_eq!(texts("r # x"), ["r", "#", "x"]);
    }

    #[test]
    fn keeps_strings_when_asked() {
        let src = "x(\"a::b\\\" c\", b\"d\", r#\"e\"# 'f') // \"g\"\n\"h\"";
        let got: Vec<(&str, usize)> =
            tokens_with_strings(src).iter().map(|t| (t.text, t.line)).collect();
        assert_eq!(
            got,
            [
                ("x", 1),
                ("(", 1),
                ("\"a::b\\\" c\"", 1),
                (",", 1),
                ("b\"d\"", 1),
                (",", 1),
                ("r#\"e\"#", 1),
                (")", 1),
                ("\"h\"", 2)
            ]
        );
    }

    #[test]
    fn lines() {
        let t = tokens("a\n/* \n */ \"\n\" b\n'\\n'\nc\n\"d \\\n e\"\nf");
        let got: Vec<(&str, usize)> = t.iter().map(|t| (t.text, t.line)).collect();
        assert_eq!(got, [("a", 1), ("b", 4), ("c", 6), ("f", 9)]);
    }
}
