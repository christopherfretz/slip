//! The readers that verify's records refuse and that the outcome digest is asked of
//! all the same (`spec/landed/migrate/WP-979.md`): what it says of each, and what
//! came of it for the image that the run ends on. One that is accepted for the texts in its
//! digest over such records is told here too (`spec/landed/migrate/WP-990.md`).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;

use super::super::{Value, json_obj, json_u64};
use super::{Answer, Covered, Digested, TextRows};

/// What the digest says of one reader that verify refuses, or that it accepts and in which
/// a name finds another entity ([`Self::by_records`]). It accepts nobody by
/// itself: the list of the image knows what refuses the reader, and decides.
#[derive(Clone, Debug)]
pub struct Over {
    pub digest: Digested,
    /// Its digest is equal and nothing bars it. Else what does, or `None` for one that
    /// is not equal. [`Covered::by_digest`] says it, as for any other reader.
    pub said: Result<Covered, Option<String>>,
    /// What the compiled comparison says, if it was asked.
    pub answer: Option<Answer>,
    /// Why the cross-check does not confirm the reader, where its answer is no refusal;
    /// `None`: it does, or there is none ([`super::not_confirmed`]).
    pub unconfirmed: Option<String>,
    /// The rows for whose texts the reader can be accepted ([`super::by_texts`]).
    pub texts: TextRows,
    /// Verify refuses the reader. Else verify accepts it, and only a name that finds another
    /// entity is against it (WP-1128).
    pub by_records: bool,
}

impl Over {
    /// Whether the compiled comparison is asked: as of any reader that the digest
    /// accepts, or does not. What it says matters for no other than these.
    pub fn asks_compiler(&self, uses: super::Use) -> bool {
        let texts = !self.digest.texts.is_empty() && self.said.is_err();
        self.said.is_ok() && uses.asks_compiler(true) || texts && uses.asks_compiler(false)
    }

    /// Why the reader stays refused though its digest is equal; `Ok`: the digest
    /// speaks for it. `None`: the digest is not equal.
    pub fn speaks(&self) -> Option<Result<&Covered, String>> {
        match (&self.said, &self.answer) {
            (Err(why), _) => why.clone().map(Err),
            (Ok(_), Some(Answer::Refused { why, differs, failed, .. })) => {
                let kind = super::DigestKind::of_check(*differs, *failed);
                Some(Err(kind.check_words("the outcome digest is equal", why)))
            }
            (Ok(covered), _) => {
                Some(match &self.unconfirmed {
                    None => Ok(covered),
                    Some(why) => Err(super::DigestKind::Unanswered
                        .check_words("the outcome digest is equal", why)),
                })
            }
        }
    }
}

/// A refusing row of verify: its kind and its entity.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Refusing {
    pub kind: String,
    pub entity: String,
}

/// What keeps a reader refused though its digest is equal
/// (`spec/landed/migrate/WP-1127.md` §1).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Bar {
    /// The digest does not speak for it: something holds it against an equal one, or verify
    /// has more against the reader than the rows that are listed.
    Unspoken,
    /// A row of the reader that no digest overrules.
    Row,
    /// Nothing of its own: the image is refused for something else.
    Image,
}

/// The readers of one image that the digest accepts over the records, and those for
/// which it is equal and that stay refused, each with its main file.
#[derive(Clone, Debug, Default)]
pub struct Overruled {
    pub accepted: BTreeMap<Digest, (String, BTreeSet<Refusing>)>,
    /// Those of them whose digest is equal but for texts, for which they are accepted
    /// (WP-990). They are in the list of these texts too.
    pub for_texts: BTreeSet<Digest>,
    /// And why, in words and as one of three cases.
    pub refused: BTreeMap<Digest, (String, String, Bar)>,
}

impl Overruled {
    pub fn is(&self, reader: Digest) -> bool {
        self.accepted.contains_key(&reader)
    }

    /// The fields of the summary beside the count of the accepted ones.
    pub fn json(&self) -> Vec<(&'static str, Value)> {
        let text = |text: &str| Value::Str(text.to_owned());
        let mut accepted: Vec<_> = self.accepted.values().collect();
        accepted.sort();
        let accepted = accepted.into_iter().map(|(main, rows)| {
            let rows = rows.iter().map(|row| {
                json_obj(vec![("kind", text(&row.kind)), ("entity", text(&row.entity))])
            });
            json_obj(vec![("reader", text(main)), ("rows", Value::Array(rows.collect()))])
        });
        let mut refused: Vec<_> = self.refused.values().collect();
        refused.sort();
        let named = refused
            .iter()
            .map(|(main, why, _)| json_obj(vec![("reader", text(main)), ("why", text(why))]));
        let refused = json_obj(vec![
            ("readers", json_u64(refused.len() as u64)),
            ("named", Value::Array(named.collect())),
        ]);
        vec![
            ("overruled_records", Value::Array(accepted.collect())),
            ("digest_equal_but_refused", refused),
        ]
    }

    /// One line of the output for each of these readers.
    pub fn lines(&self) -> Vec<String> {
        let texts = |id| self.for_texts.contains(id);
        let mut accepted: Vec<_> = self.accepted.iter().map(|(id, of)| (of, texts(id))).collect();
        accepted.sort();
        let accepted = accepted.into_iter().map(|((main, rows), texts)| {
            let digest =
                if texts { "outcome digest equal but for texts" } else { "equal outcome digest" };
            let rows: Vec<_> =
                rows.iter().map(|row| format!("{} {}", row.kind, row.entity)).collect();
            format!(
                "records overruled by an {digest}: {main}: {} row(s): {}",
                rows.len(),
                rows.join("; ")
            )
        });
        let mut refused: Vec<_> = self.refused.values().collect();
        refused.sort();
        let refused = refused.into_iter().map(|(main, why, _)| {
            format!("outcome digest equal, refused all the same: {main}: {why}")
        });
        accepted.chain(refused).collect()
    }
}
