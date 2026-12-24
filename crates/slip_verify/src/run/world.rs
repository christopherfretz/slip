//! Which builds the answers of a run are for (`spec/migrate.md` §1.1,
//! WP-710): the closed world holds only when the plan declares it and the
//! run reads every command of its databases.

use std::collections::HashSet;
use std::fmt::Write as _;

use slip_model::json::Value;
use slip_model::{Digest, Excluded, FORTRAN, FORTRAN_PREPROCESSED, Plan, Reason};

use super::{bytes, obj, path, uv};

/// The premise of a run and what it lacks of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// The plan declares its closed world.
    pub declared: bool,
    /// The first command the plan left out: its file, and why.
    pub left_out: Option<(Vec<u8>, String)>,
    /// The commands the run did not select.
    pub not_selected: Option<NotSelected>,
    /// The owned files that no command of the run reads and `--unobserved`
    /// names: how many, and the first. The world stays as it is, and what they
    /// instantiate can change.
    pub not_covered: Option<(u64, Vec<u8>)>,
    /// The commands of a language that a change of C++ code does not reach.
    pub other_language: Option<OtherLanguage>,
}

/// The Fortran commands of a plan (`spec/cdb.md` §6.3): no build that the run
/// failed to read, and still said in every report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherLanguage {
    pub count: u64,
    /// The file of the first one, as spelled in its database.
    pub first: Vec<u8>,
    /// How many of them are preprocessed, and the file of the first of those.
    pub preprocessed: Option<(u64, Vec<u8>)>,
}

impl OtherLanguage {
    /// `None` when `plan` has none.
    pub fn of(plan: &Plan) -> Option<OtherLanguage> {
        let all = || plan.excluded.iter().filter(|x| x.reason == Reason::OtherLanguage);
        let some = |rows: Vec<&Excluded>| Some((rows.len() as u64, rows.first()?.file.clone()));
        let (count, first) = some(all().collect())?;
        let preprocessed = some(all().filter(|x| x.detail == FORTRAN_PREPROCESSED).collect());
        Some(OtherLanguage { count, first, preprocessed })
    }

    /// `133 Fortran command(s) not read, the first x.f90`, and a second line
    /// when some are preprocessed.
    pub fn lines(&self) -> String {
        let first = path(&self.first);
        let mut out = format!("{} {FORTRAN} command(s) not read, the first {first}\n", self.count);
        if let Some((count, first)) = &self.preprocessed {
            let _ = writeln!(
                out,
                "{count} preprocessed {FORTRAN} command(s) among them; they can include C \
                 headers; the first {}",
                path(first)
            );
        }
        out
    }

    fn json(&self) -> Value {
        let mut row = vec![
            ("language", Value::Str(FORTRAN.to_owned())),
            ("count", uv(self.count)),
            ("first", bytes(&self.first)),
            ("preprocessed", uv(self.preprocessed.as_ref().map_or(0, |(n, _)| *n))),
        ];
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
        let left_out = plan.excluded.iter().find(unread).map(|x| {
            let colon = if x.detail.is_empty() { "" } else { ": " };
            (x.file.clone(), format!("{}{colon}{}", x.reason.name(), x.detail))
        });
        let other_language = OtherLanguage::of(plan);
        World {
            declared: plan.closed_world,
            left_out,
            not_selected,
            not_covered: None,
            other_language,
        }
    }

    /// The run answers for every build there is.
    pub fn holds(&self) -> bool {
        self.declared && self.left_out.is_none() && self.not_selected.is_none()
    }

    /// `closed` or `open`.
    pub fn name(&self) -> &'static str {
        if self.holds() { "closed" } else { "open" }
    }

    /// The lines of every text that prints a verdict: [`Self::line`], and the
    /// commands of another language, if there are any.
    pub fn lines(&self) -> String {
        let mut out = self.line();
        out.push('\n');
        out.extend(self.other_language.as_ref().map(OtherLanguage::lines));
        out
    }

    /// The world: why a declared closed world does not hold is named, never
    /// silent, and so is what the run was told to leave out.
    pub fn line(&self) -> String {
        let mut line = format!("world: {}", self.name());
        for why in self.lacks() {
            let _ = write!(line, "; {why}");
        }
        if let Some((count, first)) = &self.not_covered {
            let _ = write!(
                line,
                "; {count} owned file(s) named by --unobserved not covered, can change, the first {}",
                path(first)
            );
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
        if let Some((file, why)) = &self.left_out {
            out.push(format!("the command of {} left out ({why})", path(file)));
        }
        out
    }

    /// The members of a JSON report: `world`, beside it what the declared
    /// closed world lacks, the owned files that it does not cover, and the
    /// commands of another language.
    pub fn members(&self) -> Vec<(&'static str, Value)> {
        let mut out = vec![("world", Value::Str(self.name().to_owned()))];
        if let Some(n) = self.not_selected.as_ref().filter(|_| self.declared) {
            let row =
                obj(vec![("count", uv(n.count)), ("of", uv(n.of)), ("first", bytes(&n.first))]);
            out.push(("world_not_selected", row));
        }
        if let Some((file, why)) = self.left_out.as_ref().filter(|_| self.declared) {
            let row = obj(vec![("file", bytes(file)), ("why", Value::Str(why.clone()))]);
            out.push(("world_left_out", row));
        }
        if let Some((count, first)) = &self.not_covered {
            let row = obj(vec![("count", uv(*count)), ("first", bytes(first))]);
            out.push(("world_not_covered", row));
        }
        if let Some(other) = &self.other_language {
            out.push(("other_languages", Value::Array(vec![other.json()])));
        }
        out
    }
}
