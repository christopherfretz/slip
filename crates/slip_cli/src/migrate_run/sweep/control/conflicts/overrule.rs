//! The readers of an image that verify's records refuse and that their outcome digest
//! accepts all the same (`spec/landed/migrate/WP-979.md`). The class of what is listed
//! of a reader decides whether the digest may speak for it, so this is asked here.

use super::*;
use crate::migrate_run::second::{Digested, Overruled, Refusing, TextRows};
use crate::migrate_run::waive;

/// Why the digest does not speak for a reader of which it reads the same.
const LOST: &str = "it has no verdict";
const MORE: &str = "verify has more against it than rows";
const UNLISTED: &str = "not every row of it is recorded";
const IMAGE: &str = "the image is refused for more than its readers";

impl Judged<'_> {
    /// Whether nothing speaks against `reader` but rows of verify of the class `proof`:
    /// `Err` has what else does. `rows` are all that the list has of it.
    fn by_proof(&self, reader: Digest, rows: &[Row]) -> std::result::Result<(), String> {
        let (m, verdict) = (self.m, &self.m.verdict);
        let lost = verdict.missing.contains(&reader)
            || verdict.no_pre_image.contains(&reader)
            || m.unread.contains_key(&reader);
        if lost || rows.is_empty() {
            return Err(LOST.into());
        }
        if let Some(row) = rows.iter().find(|row| row.class != Class::Proof) {
            return Err(format!("an item of class {}: {}", row.class.name(), row.message));
        }
        // Such an image has a mover in both places, and no map of names fits it.
        let split = m.rows.of(reader).any(|(_, reason, ..)| reason == issues::SPLIT);
        if split || !m.by_rows.contains(&reader) {
            return Err(MORE.into());
        }
        Ok(())
    }

    /// The rows of `reader` that differ by the texts of strings, and its digest, if a judge
    /// can accept it for them (WP-963, WP-982) and nothing speaks against it but these,
    /// whatever verify left undecided there. Verify can refuse it too, for rows of the
    /// class `proof` alone (WP-979).
    pub(super) fn changed_texts(
        &self,
        reader: Digest,
        index: &Index<'_>,
    ) -> Option<(&TextRows, &Digested)> {
        if let Some(refusal) = self.m.verdict.emitted.get(&reader) {
            let alone = !refusal.texts.is_empty()
                && self.m.rows.of(reader).all(|(_, reason, ..)| reason == "unverified")
                && !index.found.contains_key(&reader);
            return Some((&refusal.texts, refusal.digest.as_ref().filter(|_| alone)?));
        }
        let over = self.m.verdict.over.get(&reader).filter(|over| !over.texts.is_empty())?;
        self.by_proof(reader, &self.own_rows(reader, index, None)).ok()?;
        Some((&over.texts, &over.digest))
    }

    /// The readers that the digest accepts over the records, and those that stay
    /// refused though it is equal. With them those that are accepted without a line for the
    /// texts that differ in them (WP-982). `agree`: the search has one answer for each reader.
    pub(super) fn overruled(&self, agree: bool) -> Result<(Overruled, waive::Accepted)> {
        let mut out = Overruled::default();
        if self.accepted {
            return Ok((out, waive::Accepted::default()));
        }
        let refused = self.refused();
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        for (&reader, over) in self.m.verdict.over.iter().filter(|(id, _)| refused.contains(id)) {
            let Some(speaks) = over.speaks() else { continue };
            let rows = match speaks {
                Err(why) => Err(why),
                Ok(_) => match self.by_proof(reader, &self.own_rows(reader, &index, None)) {
                    Err(why) => Err(why),
                    Ok(()) => self.refusing(reader)?,
                },
            };
            let main = self.main(&reader);
            match rows {
                Ok(rows) => drop(out.accepted.insert(reader, (main, rows))),
                Err(why) => drop(out.refused.insert(reader, (main, why))),
            }
        }
        let texts = refused.iter().map(|&reader| {
            let alone = self.changed_texts(reader, &index).is_some();
            (reader, self.main(&reader), self.said_of(reader, false), alone)
        });
        let mut by_rule = waive::by_rule(texts);
        // With nobody else against it the image has to be one that could be published.
        let of_texts = by_rule.readers();
        let is = |reader: &Digest| out.is(*reader) || of_texts.contains(reader);
        let left = !refused.iter().all(is);
        let but_for = self.m.but_for.as_ref().filter(|_| agree);
        if !left && !but_for.is_some_and(|readers| readers.iter().all(is)) {
            let all = std::mem::take(&mut out.accepted).into_iter();
            out.refused.extend(all.map(|(id, (main, _))| (id, (main, IMAGE.to_owned()))));
            by_rule = waive::Accepted::default();
        }
        Ok((out, by_rule))
    }

    /// The refused readers that are accepted for the texts in their digests, with the class
    /// of these (WP-984): without a line, or by `line`. Each by itself, so also in an image
    /// that another reader or something else holds back.
    pub fn in_core(&self, line: Option<&ClassWaiver>) -> Vec<(Digest, TextClass)> {
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        let of = |reader| {
            let alone = self.changed_texts(reader, &index).is_some();
            let class = waive::class_of(reader, &self.said_of(reader, false), alone, line)?;
            Some((reader, class))
        };
        self.refused().into_iter().filter_map(of).collect()
    }

    /// Every row for which verify refuses `reader`: the ones that it left undecided do
    /// not. The error says why they cannot all be named.
    fn refusing(&self, reader: Digest) -> Result<std::result::Result<BTreeSet<Refusing>, String>> {
        let all = self.all(reader)?;
        let rows = all.findings.iter().enumerate().filter(|(_, f)| !is_open(f.kind));
        let rows: BTreeSet<_> = rows
            .map(|(n, f)| {
                let About { kind, name, .. } = About::finding(n, f, self.image.0);
                Refusing { kind, entity: name }
            })
            .collect();
        Ok(if all.whole && !rows.is_empty() { Ok(rows) } else { Err(UNLISTED.into()) })
    }
}
