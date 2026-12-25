//! Whether verify accepted each changed text of what the compiler emits, where
//! it stands (`spec/landed/migrate/WP-713.md` §4).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::relaxed::{Accepted, text_digest};

use super::compare::{Text, Uses};
use crate::symbols::Sides;

/// The digests of a text before and now.
type Pair = (Digest, Digest);

/// The texts that verify accepted, before and now.
type Proven<'a> = BTreeSet<(&'a str, &'a str)>;

/// Why a text is not proven, and the symbol of what has it.
type Unproven = (String, Option<String>);

/// What verify's record of one command says of its changed texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// How often each change was accepted in a function or a variable, by its
    /// key.
    texts: BTreeMap<Digest, BTreeMap<Pair, u64>>,
    /// Whose symbol each is, as the front end names those of the source. One
    /// that keeps its name has a row in the image too.
    symbols: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
}

impl Recorded {
    pub fn new(accepted: &[Accepted], symbols: &Sides) -> Self {
        // One entity may be a unit of two classes, with the same texts.
        let mut by_class: BTreeMap<(Digest, GroupClass), BTreeMap<Pair, u64>> = BTreeMap::new();
        for unit in accepted {
            let Some(entity) = unit.entity else { continue };
            let texts = by_class.entry((entity, unit.class)).or_default();
            for pair in &unit.texts {
                *texts.entry(*pair).or_default() += 1;
            }
        }
        let mut out = Self::default();
        for ((entity, _), found) in by_class {
            let texts = out.texts.entry(entity).or_default();
            for (pair, n) in found {
                let most = texts.entry(pair).or_default();
                *most = n.max(*most);
            }
        }
        for row in symbols.source.iter().chain(&symbols.image) {
            out.symbols.entry(row.symbol.clone()).or_default().insert(row.key);
        }
        out
    }

    /// The texts of `uses`, those of a command that is compiled as it is
    /// written, if verify accepted each of them in the entity that has it.
    /// Else why not, and the symbol of that entity.
    pub fn proven<'a>(&self, uses: &'a Uses) -> Result<Proven<'a>, Unproven> {
        let mut out = BTreeSet::new();
        for (symbol, texts) in uses {
            let mut of_source = texts.iter().filter(|(text, _)| !text.of_function).peekable();
            if let Some((first, _)) = of_source.peek() {
                let refused = |text: &Text, why: &str| {
                    let Text { before, after, .. } = text;
                    let why = format!(
                        "a string constant changed, \"{before}\" -> \"{after}\", and {why}"
                    );
                    Err((why, symbol.clone()))
                };
                let Some(name) = symbol else {
                    return refused(first, "it stands in what has no name");
                };
                let mut keys = self.symbols.get(name.as_bytes()).into_iter().flatten();
                let accepted = match (keys.next(), keys.next()) {
                    (None, _) => {
                        return refused(first, "the front end has no name for where it stands");
                    }
                    (Some(_), Some(_)) => {
                        return refused(first, "the front end names two entities where it stands");
                    }
                    (Some(key), None) => self.texts.get(key),
                };
                for (text, used) in of_source {
                    let pair = (digest(&text.before), digest(&text.after));
                    let times = accepted.and_then(|a| a.get(&pair)).copied().unwrap_or_default();
                    if *used > times {
                        let why = format!(
                            "verify accepted this change {times} times where it is used {used} times"
                        );
                        return refused(text, &why);
                    }
                }
            }
            out.extend(texts.keys().map(|t| (t.before.as_str(), t.after.as_str())));
        }
        Ok(out)
    }
}

fn digest(text: &str) -> Digest {
    text_digest(&value(text))
}

/// The bytes that a string of the assembler stands for.
fn value(text: &str) -> Vec<u8> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes().peekable());
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        out.push(match bytes.next() {
            Some(first @ b'0'..=b'7') => {
                let mut n = u32::from(first - b'0');
                for _ in 0..2 {
                    let Some(b) = bytes.next_if(|b| matches!(b, b'0'..=b'7')) else { break };
                    n = n * 8 + u32::from(b - b'0');
                }
                n.to_le_bytes()[0]
            }
            Some(b'x' | b'X') => {
                let mut n = 0u32;
                while let Some(b) = bytes.next_if(u8::is_ascii_hexdigit) {
                    n = n.wrapping_mul(16) + char::from(b).to_digit(16).unwrap_or(0);
                }
                n.to_le_bytes()[0]
            }
            Some(b'n') => b'\n',
            Some(b't') => b'\t',
            Some(b'r') => b'\r',
            Some(b'b') => 8,
            Some(b'f') => 12,
            Some(other) => other,
            None => b'\\',
        });
    }
    out
}

#[cfg(test)]
mod tests;
