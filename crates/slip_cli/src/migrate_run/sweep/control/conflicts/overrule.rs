//! The readers of an image that verify's records refuse and that their outcome digest
//! accepts all the same (`spec/landed/migrate/WP-979.md`). The class of what is listed
//! of a reader decides whether the digest may speak for it, so this is asked here.

use super::*;
use crate::migrate_run::second::{Bar, Digested, Overruled, Refusing, TextRows};
use crate::migrate_run::waive;

/// Why the digest does not speak for a reader of which it reads the same.
const LOST: &str = "it has no verdict";
const MORE: &str = "verify has more against it than rows";
const FINDS: &str = "a name of it finds another entity";
const UNLISTED: &str = "not every row of it is recorded";
const IMAGE: &str = "the image is refused for more than its readers";

/// A reader that is accepted for the texts in its digest, their class, and the rows of the
/// records that refuse it.
pub(super) type InCore = (Digest, TextClass, BTreeSet<Refusing>);

/// Whether an image of this plan can be published for its digests. No plan that looks past a
/// collision is, none with a gap (WP-992), and no image with stays that nobody declared
/// (WP-980, WP-1123).
pub fn can_publish(p: &Projection, basis: &Basis<'_>, plan: &FoldOutput) -> bool {
    p.trace.past.plans == 0
        && basis.plan_gaps.is_empty()
        && p.trace.gaps.is_empty()
        && splits(p, basis, plan).next().is_none()
}

/// The rows of the records that are no items, since the outcome digest of their reader is
/// equal (`spec/landed/migrate/WP-1127.md`).
#[derive(Debug, Default)]
pub(super) struct UnderEqual {
    readers: BTreeSet<Digest>,
    rows: usize,
    /// The items that they would be of.
    pub ids: BTreeSet<String>,
}

impl Extend<Row> for UnderEqual {
    fn extend<T: IntoIterator<Item = Row>>(&mut self, rows: T) {
        for row in rows {
            self.rows += 1;
            self.ids.insert(row.id());
            self.readers.extend(row.reader);
        }
    }
}

impl UnderEqual {
    pub fn json(&self) -> Value {
        json_obj(vec![
            ("readers", json_u64(self.readers.len() as u64)),
            ("rows", json_u64(self.rows as u64)),
        ])
    }
}

/// Whom the digests of an image speak for ([`Judged::overruled`]).
#[derive(Debug, Default)]
pub(super) struct Spoken {
    pub over: Overruled,
    /// Those that are accepted for their texts.
    pub by_texts: waive::Accepted,
    /// Every refused reader is accepted here, and the image is refused all the same.
    pub image_refused: bool,
}

/// Whether the digest speaks for the reader of `row`, which stays refused for something else.
fn speaks_for(over: &Overruled, row: &Row) -> bool {
    let of = row.reader.and_then(|reader| over.refused.get(&reader));
    of.is_some_and(|(.., bar)| *bar != Bar::Unspoken)
}

impl Judged<'_> {
    /// What verify's records may have against a reader that its digest accepts, equal or
    /// for its texts (`spec/landed/migrate/WP-990.md` §1): rows of the class `proof` alone.
    /// The result has those that refuse it, and is empty where rows are only left
    /// undecided. `Err` has what else speaks against it. `rows` are all that the list has of
    /// it.
    pub(super) fn by_proof(
        &self,
        reader: Digest,
        rows: &[Row],
    ) -> Result<std::result::Result<BTreeSet<Refusing>, (Bar, String)>> {
        let (m, verdict) = (self.m, &self.m.verdict);
        let lost = verdict.missing.contains(&reader)
            || verdict.no_pre_image.contains(&reader)
            || m.unread.contains_key(&reader);
        if lost || rows.is_empty() {
            return Ok(Err((Bar::Unspoken, LOST.into())));
        }
        let over = verdict.over.get(&reader);
        // WP-1128: where the digest judges and is equal, it answers what a name finds that
        // finds another entity. One that differs by texts settles no name: the gate leaves
        // the place refuted then, so the image could not be published.
        let equal = over.is_some_and(|over| matches!(over.speaks(), Some(Ok(_))));
        let names = self.digest_judges && equal;
        let settled = |row: &Row| row.class == Class::Proof || names && row.class == Class::Binding;
        if let Some(row) = rows.iter().find(|row| !settled(row)) {
            let why = format!("an item of class {}: {}", row.class.name(), row.message);
            return Ok(Err((Bar::Row, why)));
        }
        // Such an image has a mover in both places, and no map of names fits it.
        let split = m.rows.of(reader).any(|(_, reason, ..)| reason == issues::SPLIT);
        // Of a reader in `emitted` verify itself says that it is accepted or that its rows
        // leave it open, so there is no more against it. An equal digest accepts it then.
        // One in `over` that verify accepts is refused for a name alone (WP-1128).
        let refused = over.is_some_and(|over| over.by_records);
        if split || refused && !m.by_rows.contains(&reader) {
            return Ok(Err((Bar::Unspoken, MORE.into())));
        }
        // Else nothing accepts such a reader where verify does not refuse it.
        let finds = m.found.iter().any(|found| found.reader == reader)
            || m.rows.of(reader).any(|(_, reason, ..)| reason == "binding");
        if !refused && finds && !names {
            return Ok(Err((Bar::Row, FINDS.into())));
        }
        let (mut refusing, whole) = self.refusing(reader)?;
        // No finding says what such a name finds.
        if names {
            refusing.extend(rows.iter().filter_map(|row| self.finding_other(row)));
        }
        if refused && !whole || over.is_some() && refusing.is_empty() {
            return Ok(Err((Bar::Unspoken, UNLISTED.into())));
        }
        Ok(Ok(refusing))
    }

    /// The rows of `reader` that differ by the texts of strings, and its digest, if a judge
    /// can accept it for them (WP-963, WP-982) and verify's records have no more against it
    /// than an equal digest may overrule ([`Self::by_proof`]); with the rows it overrules.
    pub(super) fn changed_texts(
        &self,
        reader: Digest,
        index: &Index<'_>,
    ) -> Result<Option<(&TextRows, &Digested, BTreeSet<Refusing>)>> {
        let verdict = &self.m.verdict;
        let said = match verdict.emitted.get(&reader) {
            Some(refusal) => refusal.digest.as_ref().map(|digest| (&refusal.texts, digest)),
            None => verdict.over.get(&reader).map(|over| (&over.texts, &over.digest)),
        };
        let Some((texts, digest)) = said.filter(|(texts, _)| !texts.is_empty()) else {
            return Ok(None);
        };
        let rows = self.by_proof(reader, &self.own_rows(reader, index, None))?;
        Ok(rows.ok().map(|rows| (texts, digest, rows)))
    }

    /// The readers that the digest accepts over the records, and those that stay
    /// refused though it is equal. With them those that are accepted for the texts that differ
    /// in them, without a line (WP-982) or by [`Self::line`] (WP-963): of these the first has
    /// each one that the records refuse (WP-990). Such a reader is accepted whoever else
    /// refuses the image, and whatever else is wrong with it (`spec/landed/migrate/WP-1146.md`
    /// §1). `agree`: the search has one answer for each reader.
    pub(super) fn overruled(&self, agree: bool) -> Result<Spoken> {
        let mut out = Overruled::default();
        if self.accepted {
            return Ok(Spoken::default());
        }
        let refused = self.refused();
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        for (&reader, over) in self.m.verdict.over.iter().filter(|(id, _)| refused.contains(id)) {
            let Some(speaks) = over.speaks() else { continue };
            let rows = match speaks {
                Err(why) => Err((Bar::Unspoken, why)),
                Ok(_) => self.by_proof(reader, &self.own_rows(reader, &index, None))?,
            };
            let main = self.main(&reader);
            match rows {
                Ok(rows) => drop(out.accepted.insert(reader, (main, rows))),
                Err((bar, why)) => drop(out.refused.insert(reader, (main, why, bar))),
            }
        }
        let mut texts = Vec::new();
        let mut refusing = BTreeMap::new();
        for &reader in &refused {
            let rows = self.changed_texts(reader, &index)?.map(|(.., rows)| rows);
            texts.push((reader, self.main(&reader), self.said_of(reader, false), rows.is_some()));
            refusing.extend(rows.map(|rows| (reader, rows)));
        }
        let by_texts = waive::by_texts(texts.into_iter(), self.line);
        // With nobody else against it the image has to be one that could be published.
        let of_texts = by_texts.readers();
        refusing.retain(|reader, _| of_texts.contains(reader));
        self.list_overruled(&mut out, refusing);
        let is = |reader: &Digest| out.is(*reader) || of_texts.contains(reader);
        let left = !refused.iter().all(is);
        let but_for = self.m.but_for.as_ref().filter(|_| agree);
        let image_refused = !left && !but_for.is_some_and(|readers| readers.iter().all(is));
        if image_refused {
            let all = std::mem::take(&mut out.accepted).into_iter();
            let (texts, equal): (BTreeMap<_, _>, BTreeMap<_, _>) =
                all.partition(|(id, _)| out.for_texts.contains(id));
            out.accepted = texts;
            let barred = |main| (main, IMAGE.to_owned(), Bar::Image);
            out.refused.extend(equal.into_iter().map(|(id, (main, _))| (id, barred(main))));
        }
        Ok(Spoken { over: out, by_texts, image_refused })
    }

    /// Whether the digest accepts every refused reader of the image, with the line that accepts
    /// a name's text, and nothing else holds the image back.
    pub fn end_accepts(&self) -> Result<bool> {
        let Spoken { over, by_texts, image_refused } = self.overruled(true)?;
        let (refused, texts) = (self.refused(), by_texts.readers());
        let is = |id: &Digest| over.is(*id) || texts.contains(id);
        Ok(!image_refused && !refused.is_empty() && refused.iter().all(is))
    }

    /// Takes from `rows` what verify's records find in a reader whose digest is equal, where
    /// the digest speaks for the reader and a row of it that no digest overrules, or the image
    /// alone, keeps it refused: there is nothing to act on in such a row. A name that finds
    /// another entity stays, for it can be what holds the image. If nothing would be left to
    /// say why the image is refused, all stay (`spec/landed/migrate/WP-1127.md` §1, §2).
    pub(super) fn under_an_equal_digest(
        &self,
        rows: &mut Vec<Row>,
        over: &Overruled,
        accepted: bool,
    ) -> UnderEqual {
        let speaks = |row: &Row| speaks_for(over, row);
        let is_under = |row: &Row| {
            let finding = row.finding.is_some() && row.class == Class::Proof;
            finding && row.kind != DENOTES_OTHER && speaks(row)
        };
        if !self.digest_judges || !rows.iter().any(is_under) {
            return UnderEqual::default();
        }
        let left = rows.iter().any(|row| !is_under(row));
        let of_image = || {
            !self.reasons(&[], false, accepted).is_empty()
                || !self.openings().is_empty()
                || !accepted && !self.open_places(&[], false).is_empty()
        };
        if !left && !of_image() {
            return UnderEqual::default();
        }
        let mut out = UnderEqual::default();
        out.extend(rows.extract_if(.., |row| is_under(row)));
        out
    }

    /// Whether a row says that a name finds the entity with which the image joins its own, in a
    /// reader for which an equal digest speaks. The item of the two declarations has all that
    /// such a row says (`spec/landed/migrate/WP-1152.md` §3). The other rows with two rivals
    /// are of an error in the image and of a move that the digest refuses. Neither is in a
    /// reader with an equal digest, so none needs the kind of the row.
    pub(super) fn joined_names<'o>(&self, over: &'o Overruled) -> impl Fn(&Row) -> bool + use<'o> {
        let issues = self.m.verdict.issues.iter().filter(|_| self.digest_judges);
        let pairs: BTreeSet<_> =
            issues.filter_map(|issue| self.merged(issue)).map(|row| row.rivals).collect();
        move |row| pairs.contains(&row.rivals) && speaks_for(over, row)
    }

    /// The refused readers that are accepted for the texts in their digests, with the class
    /// of these (WP-984): without a line, or by [`Self::line`]. Each by itself, so also in an
    /// image that another reader or something else holds back. With the rows of the records
    /// that each is accepted over (WP-990).
    pub fn in_core(&self) -> Result<Vec<InCore>> {
        let index = Index::new(self.m, &self.p.ladders, self.basis.tracks);
        let mut out = Vec::new();
        for reader in self.refused() {
            let Some((.., rows)) = self.changed_texts(reader, &index)? else { continue };
            let class = waive::class_of(reader, &self.said_of(reader, false), true, self.line);
            out.extend(class.map(|class| (reader, class, rows)));
        }
        Ok(out)
    }

    /// Adds to `out` those of `accepted`, which are accepted for their texts, that verify's
    /// records refuse, each with its rows (WP-990). One of which they only leave rows
    /// undecided is not of them, as where the digest is equal.
    pub(super) fn list_overruled(
        &self,
        out: &mut Overruled,
        accepted: impl IntoIterator<Item = (Digest, BTreeSet<Refusing>)>,
    ) {
        for (id, rows) in accepted {
            if !rows.is_empty() {
                out.accepted.insert(id, (self.main(&id), rows));
                out.for_texts.insert(id);
            }
        }
    }

    /// What is told of a name that finds another entity: that entity.
    fn finding_other(&self, row: &Row) -> Option<Refusing> {
        let (after, told) = row.told.as_ref().filter(|_| row.kind == DENOTES_OTHER)?;
        let name = Some(told.name.clone()).filter(|name| !name.is_empty());
        Some(Refusing { kind: row.kind.clone(), entity: self.words_of(after, name) })
    }

    /// Every row for which verify refuses `reader`: the ones that it left undecided do
    /// not. And whether its shard keeps all of its rows. An equal digest accepts a reader
    /// that verify cannot decide without that, so what is told of it says so.
    fn refusing(&self, reader: Digest) -> Result<(BTreeSet<Refusing>, bool)> {
        let all = self.all(reader)?;
        let rows = all.findings.iter().enumerate().filter(|(_, f)| !is_open(f.kind));
        let rows = rows.map(|(n, f)| {
            let About { kind, name, .. } = About::finding(n, f, self.image.0);
            Refusing { kind, entity: name }
        });
        let mut rows: BTreeSet<_> = rows.collect();
        // What is left undecided comes last.
        if !all.whole && all.findings.last().is_some_and(|f| !is_open(f.kind)) {
            let entity = "rows that the verdict does not keep".to_owned();
            rows.insert(Refusing { kind: "More".to_owned(), entity });
        }
        Ok((rows, all.whole))
    }
}
