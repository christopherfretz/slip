//! Which builds the answers of a run are for (`spec/migrate.md` §1.1,
//! WP-710): the closed world holds only when the plan declares it and the
//! run reads every command of its databases.

use std::collections::HashSet;
use std::fmt::Write as _;

use slip_model::json::Value;
use slip_model::{Digest, Plan, Reason};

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
        let left_out = plan.excluded.iter().find(|x| x.reason != Reason::NotACompile).map(|x| {
            let colon = if x.detail.is_empty() { "" } else { ": " };
            (x.file.clone(), format!("{}{colon}{}", x.reason.name(), x.detail))
        });
        World { declared: plan.closed_world, left_out, not_selected }
    }

    /// The run answers for every build there is.
    pub fn holds(&self) -> bool {
        self.declared && self.left_out.is_none() && self.not_selected.is_none()
    }

    /// `closed` or `open`.
    pub fn name(&self) -> &'static str {
        if self.holds() { "closed" } else { "open" }
    }

    /// The line of every text that prints a verdict: why a declared closed
    /// world does not hold is named, never silent.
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
        if let Some((file, why)) = &self.left_out {
            out.push(format!("the command of {} left out ({why})", path(file)));
        }
        out
    }

    /// The members of a JSON report: `world`, and beside it what the declared
    /// closed world lacks.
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
        out
    }
}
