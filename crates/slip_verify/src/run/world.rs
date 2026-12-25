//! Which builds the answers of a run are for (`spec/migrate.md` §1.1,
//! WP-710): the closed world holds only when the plan declares it and the
//! run reads every C++ command of its databases. What a run says and does
//! about a command it did not read is decided here (WP-453).

use std::collections::HashSet;
use std::fmt::Write as _;

use slip_model::json::Value;
use slip_model::{
    ASSEMBLER, C, Digest, Excluded, FORTRAN, FORTRAN_PREPROCESSED, Origin, Plan, Reason,
};

use super::{bytes, obj, path, uv};

/// What no run can check (`spec/migrate.md` §1.1). It holds in both worlds,
/// also for a database that names every command it should.
pub const NOT_CHECKED: &str = "not checked: names that only a command outside this database \
                               declares, or a library that no command of it reads";

/// The premise of a run and what it lacks of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// The plan declares its closed world.
    pub declared: bool,
    /// The commands the plan left out, in its order.
    pub left_out: Vec<LeftOut>,
    /// The commands the run did not select.
    pub not_selected: Option<NotSelected>,
    /// The commands of the languages that a change of C++ code does not reach.
    pub other_languages: Vec<OtherLanguage>,
}

/// A command of the database that the plan left out: a build nobody reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub origin: Origin,
    /// Its file, as spelled in its database.
    pub file: Vec<u8>,
    /// Why the plan has no observer for it.
    pub why: String,
    /// The user named it as one the run may leave out. The world stays open.
    pub accepted: bool,
}

/// The commands of a plan in one other language (`spec/cdb.md` §6.3): no
/// build that the run failed to read, and still said in every report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherLanguage {
    /// Its name, that of preprocessed Fortran included.
    pub language: &'static str,
    pub count: u64,
    /// The file of the first one, as spelled in its database.
    pub first: Vec<u8>,
    /// Fortran alone: how many of them are preprocessed, and the file of the
    /// first of those.
    pub preprocessed: Option<(u64, Vec<u8>)>,
}

impl OtherLanguage {
    /// One row for each language that `plan` has.
    pub fn of(plan: &Plan) -> Vec<OtherLanguage> {
        let some = |rows: Vec<&Excluded>| Some((rows.len() as u64, rows.first()?.file.clone()));
        let rows = |details: &[&str]| {
            let of = |x: &&Excluded| {
                x.reason == Reason::OtherLanguage && details.contains(&x.detail.as_str())
            };
            some(plan.excluded.iter().filter(of).collect())
        };
        [FORTRAN, C, ASSEMBLER]
            .into_iter()
            .filter_map(|language| {
                let preprocessed = (language == FORTRAN).then(|| rows(&[FORTRAN_PREPROCESSED]));
                let (count, first) = if language == FORTRAN {
                    rows(&[FORTRAN, FORTRAN_PREPROCESSED])?
                } else {
                    rows(&[language])?
                };
                let preprocessed = preprocessed.flatten();
                Some(OtherLanguage { language, count, first, preprocessed })
            })
            .collect()
    }

    /// `133 Fortran command(s) not read, the first x.f90`, and a second line
    /// when some are preprocessed.
    pub fn lines(&self) -> String {
        let mut out = String::new();
        let OtherLanguage { language, count, first, preprocessed } = self;
        let _ = writeln!(out, "{count} {language} command(s) not read, the first {}", path(first));
        if let Some((count, first)) = preprocessed {
            let _ = writeln!(
                out,
                "{count} preprocessed {language} command(s) among them; they can include C \
                 headers; the first {}",
                path(first)
            );
        }
        out
    }

    fn json(&self) -> Value {
        let mut row = vec![
            ("language", Value::Str(self.language.to_owned())),
            ("count", uv(self.count)),
            ("first", bytes(&self.first)),
        ];
        if self.language == FORTRAN {
            row.push(("preprocessed", uv(self.preprocessed.as_ref().map_or(0, |(n, _)| *n))));
        }
        if let Some((_, first)) = &self.preprocessed {
            row.push(("first_preprocessed", bytes(first)));
        }
        obj(row)
    }
}

/// See [`World::not_selected`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotSelected {
    pub count: u64,
    /// The commands of the plan.
    pub of: u64,
    /// The main file of the first one in plan order.
    pub first: Vec<u8>,
}

impl World {
    /// The world of a run that selects the observers `selected` of `plan`. A
    /// command it does not read is a build nobody observes.
    pub fn of(plan: &Plan, selected: impl IntoIterator<Item = Digest>) -> World {
        let selected: HashSet<Digest> = selected.into_iter().collect();
        let mut rest = plan.observers.iter().filter(|o| !selected.contains(&o.id));
        let not_selected = rest.next().map(|o| NotSelected {
            count: 1 + rest.count() as u64,
            of: plan.observers.len() as u64,
            first: o.main.path.clone(),
        });
        let unread = |x: &&Excluded| x.reason != Reason::NotACompile && !plan.is_beside(x);
        let left_out = plan.excluded.iter().filter(unread).map(|x| {
            let colon = if x.detail.is_empty() { "" } else { ": " };
            let why = format!("{}{colon}{}", x.reason.name(), x.detail);
            let origin = Origin { configuration: x.configuration, entry: x.entry };
            LeftOut { origin, file: x.file.clone(), why, accepted: false }
        });
        World {
            declared: plan.closed_world,
            left_out: left_out.collect(),
            not_selected,
            other_languages: OtherLanguage::of(plan),
        }
    }

    /// Every C++ command of the databases was read, and the plan declares
    /// that there is no other build.
    pub fn holds(&self) -> bool {
        self.declared && self.left_out.is_empty() && self.not_selected.is_none()
    }

    /// The user's word for the commands that `named` matches: the run may
    /// answer without them. Returns whether there is one.
    pub fn accept(&mut self, mut named: impl FnMut(&LeftOut) -> bool) -> bool {
        let mut any = false;
        for command in self.left_out.iter_mut().filter(|c| named(c)) {
            command.accepted = true;
            any = true;
        }
        any
    }

    /// The commands without which the run gives no answer: the plan declares
    /// the closed world, they were left out of it, and the user accepted
    /// none of them.
    pub fn unanswered(&self) -> impl Iterator<Item = &LeftOut> {
        self.left_out.iter().filter(|c| self.declared && !c.accepted)
    }

    /// `closed` or `open`.
    pub fn name(&self) -> &'static str {
        if self.holds() { "closed" } else { "open" }
    }

    /// The lines of every text that prints a verdict: [`Self::line`], and the
    /// commands of other languages, if there are any.
    pub fn lines(&self) -> String {
        let mut out = self.line();
        out.push('\n');
        out.extend(self.other_languages.iter().map(OtherLanguage::lines));
        out
    }

    /// The world: why a declared closed world does not hold is named, never
    /// silent.
    pub fn line(&self) -> String {
        let mut line = format!("world: {}", self.name());
        for why in self.lacks() {
            let _ = write!(line, "; {why}");
        }
        line
    }

    /// What keeps the declared closed world from holding.
    pub(super) fn lacks(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.declared {
            return out;
        }
        if let Some(n) = &self.not_selected {
            out.push(format!(
                "{} of {} command(s) of the database not selected, the first {}",
                n.count,
                n.of,
                path(&n.first)
            ));
        }
        for (accepted, by) in [(false, ""), (true, " by the user's word")] {
            let mut rows = self.left_out.iter().filter(|c| c.accepted == accepted);
            let Some(LeftOut { file, why, .. }) = rows.next() else { continue };
            out.push(match 1 + rows.count() {
                1 => format!("the command of {} left out{by} ({why})", path(file)),
                n => format!("{n} command(s) left out{by}, the first {} ({why})", path(file)),
            });
        }
        out
    }

    /// The members of a JSON report: `world`, beside it what the declared
    /// closed world lacks, and the commands of other languages.
    pub fn members(&self) -> Vec<(&'static str, Value)> {
        let mut out = vec![("world", Value::Str(self.name().to_owned()))];
        if let Some(n) = self.not_selected.as_ref().filter(|_| self.declared) {
            let row =
                obj(vec![("count", uv(n.count)), ("of", uv(n.of)), ("first", bytes(&n.first))]);
            out.push(("world_not_selected", row));
        }
        if self.declared && !self.left_out.is_empty() {
            let row = |c: &LeftOut| {
                obj(vec![
                    ("file", bytes(&c.file)),
                    ("why", Value::Str(c.why.clone())),
                    ("accepted", Value::Bool(c.accepted)),
                ])
            };
            out.push(("world_left_out", Value::Array(self.left_out.iter().map(row).collect())));
        }
        if !self.other_languages.is_empty() {
            let rows = self.other_languages.iter().map(OtherLanguage::json).collect();
            out.push(("other_languages", Value::Array(rows)));
        }
        out
    }
}
