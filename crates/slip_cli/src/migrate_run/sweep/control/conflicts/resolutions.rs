//! WP-951. What can be done about a cause, for the one who chooses
//! (`spec/landed/migrate/WP-951.md`). Nothing here is applied, and nothing here
//! changes a verdict.
use super::*;
use crate::args::{self, MigrateRunArgs};
use crate::migrate_run::renames::rename_command;
use slip_model::designator::Designator;
use slip_model::keys::{KeyKind, Name};
use slip_model::migrate::{ClassWaiver, DestDeclKind, Policy};
use slip_model::transform::Ownership;
use slip_reduce::fold::PinNames;

/// Whether `slip rename` verifies a fresh name where a reader is compiled as C++20 or
/// later (WP-948). The one place that says so.
const RENAME_FRESH_NAME: bool = true;
const FRESH_NAME: &str = "rename-fresh-name";
const RENAME_KIND: &str = "rename-kind";

/// The step of an item that a run with more judgments can settle.
pub(super) const RERUN: &str = "rerun";

/// The files of the lines, beside the list.
pub(super) const PROPOSED: &str = "steps.proposed";
pub(super) const NEXT: &str = "steps.next";

/// What `tool_gaps` says of a gap that an entry `needs`.
fn gap(id: &str) -> &'static str {
    match id {
        FRESH_NAME => {
            "`slip rename` does not verify a new name where a reader is compiled as C++20 or later"
        }
        _ => "`slip rename` of this version does not take the kind of the entity",
    }
}

/// An entity of an item, as the rules read it.
#[derive(Clone, Debug)]
pub(super) struct Side {
    pub key: Digest,
    /// As the reports name it.
    pub label: Option<String>,
    /// Its namespaces and its name, if each of them is an identifier.
    pub path: Option<Vec<String>>,
    pub kind: Option<KeyKind>,
    pub moves: bool,
    /// One of the two that compete for the name. Only such an entity has a rename.
    pub rival: bool,
    pub owned: bool,
}

/// What the rules read of an item.
#[derive(Clone, Debug, Default)]
pub(super) struct Cause<'a> {
    pub id: &'a str,
    pub class: &'a str,
    /// The subjects, else the movers around the place.
    pub sides: Vec<Side>,
    /// The movers that the notes of an error name.
    pub noted: Vec<Side>,
    pub evidence: &'a str,
    /// Each row has the same digest on both sides and is only not certified.
    pub equal: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Resolution {
    pub step: &'static str,
    /// For the steps file.
    pub line: Option<String>,
    pub command: Option<String>,
    pub effect: String,
    /// When to take it, if it is not simply one of several ways.
    pub when: Option<&'static str>,
    /// It leaves the cause where it is.
    pub workaround: bool,
    pub needs: Option<&'static str>,
    /// The qualified name that it is about.
    of: Option<String>,
}

/// Whether a `waive` line is offered: each row of the item is equal on both sides and
/// only not certified. This is the one place that asks, for the steps of an item and
/// for what a closed world leaves out of the list (WP-974).
pub(super) fn only_uncertified(class: &str, equal: bool) -> bool {
    class == "proof" && equal
}

impl Resolution {
    pub fn json(&self) -> Value {
        let mut fields = vec![
            ("step", Value::Str(self.step.into())),
            ("line", or_null(self.line.as_deref())),
            ("command", or_null(self.command.as_deref())),
            ("effect", Value::Str(self.effect.clone())),
        ];
        fields.extend(self.when.map(|when| ("when", Value::Str(when.into()))));
        if self.workaround {
            fields.push(("workaround", Value::Bool(true)));
        }
        fields.extend(self.needs.map(|id| ("needs", Value::Str(id.into()))));
        json_obj(fields)
    }
}

/// What the survey says of names, read when a list is written.
#[derive(Default)]
pub(super) struct Names {
    /// Every name in a namespace under one of the two roots.
    taken: BTreeSet<Vec<u8>>,
    /// The destination's functions by key, and its other names as they are written.
    functions: BTreeMap<Digest, Vec<Vec<u8>>>,
    others: BTreeMap<String, Vec<Vec<u8>>>,
    /// The functions, and apart from them the rest, that a file declares which is
    /// not owned. A rename is of every one of the name.
    foreign: BTreeSet<(bool, Vec<Vec<u8>>)>,
    /// How much of `--to` is a namespace already.
    depth: u64,
}

impl Names {
    pub fn read(survey: &blame::Survey, store: &Store, files: &Ownership) -> Result<Self> {
        let mut names = Self::default();
        survey.declared_names(store, |found| {
            let foreign = !files.is_owned(&found.file);
            names.depth = names.depth.max(found.depth);
            for d in found.destination {
                names.taken.insert(d.ident.clone());
                let path: Vec<_> = d.ns_path.iter().chain([&d.ident]).cloned().collect();
                if foreign && d.kind != DestDeclKind::Namespace {
                    names.foreign.insert((d.kind != DestDeclKind::Other, path.clone()));
                }
                match d.kind {
                    DestDeclKind::Function(key) | DestDeclKind::GreedyTemplate(key) => {
                        names.functions.insert(key, path);
                    }
                    DestDeclKind::Namespace => {}
                    DestDeclKind::Other => {
                        let name = String::from_utf8_lossy(&path.join(&b"::"[..])).into_owned();
                        names.others.insert(name, path);
                    }
                }
            }
            for e in found.roots {
                // Not a member of a class, which has the path of the class.
                if foreign && (e.unit == e.key || e.is_hidden_friend) {
                    let path = e.namespace_path.iter().chain([&e.ident]).cloned().collect();
                    names.foreign.insert((kind_word(e.kind) == Some("function"), path));
                }
                // An unlisted namespace has its name in the path of its members.
                names.taken.extend(e.namespace_path);
                names.taken.insert(e.ident);
            }
            names.taken.extend(found.namespaces.into_iter().flatten());
        })?;
        Ok(names)
    }

    #[cfg(test)]
    pub fn of(taken: &[&str]) -> Self {
        let taken = taken.iter().map(|n| n.as_bytes().to_vec()).collect();
        Self { taken, depth: 1, ..Self::default() }
    }

    /// The path of an entity that the destination has already.
    pub fn resident(&self, key: &Digest, name: &str) -> Option<Vec<String>> {
        plain(self.functions.get(key).or_else(|| self.others.get(name))?)
    }

    /// Whether a file that is not owned declares one of what the path names.
    fn is_foreign(&self, path: &[String], function: bool) -> bool {
        let path = path.iter().map(|part| part.as_bytes().to_vec()).collect();
        self.foreign.contains(&(function, path))
    }

    /// `T_old`, else `T_old_2` to `T_old_9`: the first that neither side has, as
    /// far as the survey records names. No two underscores meet, since such a name
    /// is reserved.
    fn free(&self, name: &str, root: &str) -> Option<String> {
        let first = format!("{}_{}", name.trim_end_matches('_'), root.trim_start_matches('_'));
        let more = (2..=9).map(|n| format!("{first}_{n}"));
        let mut all = std::iter::once(first.clone()).chain(more);
        all.find(|new| !self.taken.contains(new.as_bytes()))
    }
}

/// The components as text, if a command can name each of them.
fn plain(path: &[Vec<u8>]) -> Option<Vec<String>> {
    let one = |part: &Vec<u8>| {
        let text = std::str::from_utf8(part).ok()?;
        let letter = |b: u8| b.is_ascii_alphabetic() || b == b'_';
        let mut bytes = text.bytes();
        let fits =
            bytes.next().is_some_and(letter) && bytes.all(|b| letter(b) || b.is_ascii_digit());
        fits.then(|| text.to_owned())
    };
    path.iter().map(one).collect()
}

/// None if a namespace around it has no name, or its name is no identifier.
pub(super) fn path_of(name: &Designator) -> Option<Vec<String>> {
    let Name::Identifier(ident) = &name.name else { return None };
    let named = name.scope.iter().all(|part| !part.unnamed);
    let scope = name.scope.iter().map(|part| part.name.clone());
    plain(&scope.chain([ident.clone()]).collect::<Vec<_>>()).filter(|_| named)
}

/// Whether an item of the class is for the owner of the tool.
pub(super) fn to_file(class: &str) -> bool {
    matches!(class, "spelling" | "unattributed" | "search_budget" | PLAN)
}

/// The word of `--kind`. No other kind has a rename here: that of a namespace
/// (WP-998) is not offered.
fn kind_word(kind: KeyKind) -> Option<&'static str> {
    match kind {
        KeyKind::Function | KeyKind::FunctionTemplate => Some("function"),
        KeyKind::Variable | KeyKind::VariableTemplate => Some("variable"),
        KeyKind::Class => Some("class"),
        _ => None,
    }
}

/// WP-980. The `stay` line of each of the movers `kept`, which stay for an opening that
/// is not written. With these lines the same movers stay and no others: a line has the
/// name if the policy binds just those of `kept` that have it, else the unit id. `names`
/// is what the policy binds in this run. A mover that no line can name is not in the
/// result.
pub(super) fn stay_lines(
    kept: &BTreeSet<Digest>,
    names: &BTreeMap<Digest, PinNames>,
) -> BTreeMap<Digest, String> {
    let entry_of = |key: &Digest| names.get(key).and_then(|of| of.by_name.as_ref());
    let mut same = BTreeMap::<_, BTreeSet<Digest>>::new();
    for key in kept {
        if let Some((entry, _)) = entry_of(key) {
            same.entry(entry).or_default().insert(*key);
        }
    }
    let line = |key: &Digest| {
        let by_name = entry_of(key).filter(|(entry, bound)| same[entry] == *bound);
        let by_id = || names.get(key)?.by_id.then(|| format!("stay @{key}"));
        by_name.map(|(entry, _)| entry.to_string()).or_else(by_id)
    };
    kept.iter().filter_map(|key| Some((*key, line(key)?))).collect()
}

/// What the entries of one list share.
pub(super) struct Rules<'a> {
    pub args: &'a MigrateRunArgs,
    /// The lines of [`stay_lines`].
    pub kept: BTreeMap<Digest, String>,
    pub names: &'a Names,
    /// The last part of the old root.
    pub root: &'a str,
    /// A reader is compiled as C++20 or later.
    pub cxx20: bool,
    /// The steps file has the line `waive-class name-text`.
    pub names_waived: bool,
}

/// WP-1122. The step of an item whose place has the spellings `left`. The search takes one while
/// twice its judgments are under the limit (`late_is_over`), and other steps can come first.
pub(super) fn rerun(left: &[String], judges: u64) -> Resolution {
    let least = (judges + left.len() as u64).saturating_mul(2).saturating_sub(1);
    Resolution {
        step: RERUN,
        effect: format!(
            "the search goes on with {} at a `--judge-rounds` of at least {least}",
            quoted(left)
        ),
        ..Resolution::default()
    }
}

/// The texts as the list has them in a line.
pub(super) fn quoted(texts: &[String]) -> String {
    let texts: Vec<_> = texts.iter().map(|text| format!("`{text}`")).collect();
    texts.join(", ")
}

impl Rules<'_> {
    /// WP-997. A moving namespace stays if all that is in it does: it has no label if
    /// nothing is. The migration is then not complete, so this is the last step.
    fn namespace_stays(side: &Side) -> Option<Resolution> {
        let name = side.label.as_ref()?;
        let line = format!("stay {name}::*");
        let read = Policy::parse(&line).ok()?;
        let same = matches!(&read.entries[..], [entry] if entry.to_string() == line);
        same.then(|| Resolution {
            step: "stay",
            line: Some(line),
            effect: format!("{name} does not move"),
            when: Some("only if the namespace has to keep its old root"),
            of: Some(name.clone()),
            ..Resolution::default()
        })
    }

    fn stay(&self, side: &Side) -> Resolution {
        // The label if the policy reads it back as it is, else the key.
        let label = || {
            let line = format!("stay {}", side.label.as_ref()?);
            let read = Policy::parse(&line).ok()?;
            (read.entries.len() == 1 && read.entries[0].to_string() == line).then_some(line)
        };
        let line = self.kept.get(&side.key).cloned().or_else(label);
        let name = side.label.clone().unwrap_or_else(|| side.key.to_string());
        Resolution {
            step: "stay",
            line: Some(line.unwrap_or_else(|| format!("stay @{}", side.key))),
            effect: format!("{name} does not move"),
            of: side.path.as_ref().map(|path| path.join("::")),
            ..Resolution::default()
        }
    }

    /// None if the entity does not compete for the name, if no command can rename
    /// it, or if every proposed name is taken.
    fn rename(&self, side: &Side) -> Option<Resolution> {
        let path = side.path.as_ref().filter(|_| side.owned && side.rival)?;
        let (from, kind) = (path.join("::"), kind_word(side.kind?)?);
        if self.names.is_foreign(path, kind == "function") {
            return None;
        }
        let new = self.names.free(path.last()?, self.root)?;
        let (words, command) =
            rename_command(self.args, self.names.depth, (&from, &new, Some(kind)))?;
        let needs = if args::parse(&words).is_err() {
            Some(RENAME_KIND)
        } else {
            (self.cxx20 && !RENAME_FRESH_NAME).then_some(FRESH_NAME)
        };
        Some(Resolution {
            step: "rename",
            line: Some(format!("rename {from} {new} {kind}")),
            command: Some(command),
            effect: format!("each {kind} `{from}` is named `{new}`, and the two names do not meet"),
            needs,
            of: Some(from),
            ..Resolution::default()
        })
    }

    /// The recommended one first.
    pub fn of(&self, cause: &Cause<'_>) -> Vec<Resolution> {
        if cause.class == PLAN {
            // WP-999. It already stays in the plan of the list, and a line that says so can
            // take from another reader what the image gave it. The report says what to do.
            return Vec::new();
        }
        let movers = || cause.sides.iter().filter(|side| side.moves);
        let others = cause.sides.iter().filter(|side| !side.moves);
        let renames: Vec<_> = movers().chain(others).filter_map(|side| self.rename(side)).collect();
        if let Some(space) = movers().find(|side| side.kind == Some(KeyKind::Namespace)) {
            // No command renames a namespace. The first step has no line, so none is proposed.
            let by_hand = Resolution {
                step: "rename",
                effect: "rename the namespace in the source by hand, then run again".into(),
                ..Resolution::default()
            };
            let stay = Self::namespace_stays(space);
            return [by_hand].into_iter().chain(renames).chain(stay).collect();
        }
        let stays: Vec<_> = movers().map(|side| self.stay(side)).collect();
        if cause.class.starts_with("collision/") {
            // A rename that the tool cannot do yet comes after what it can.
            let (last, first): (Vec<_>, _) = renames.into_iter().partition(|r| r.needs.is_some());
            return first.into_iter().chain(stays).chain(last).collect();
        }
        let mut out = stays;
        if cause.class == NAME_TEXT {
            for stay in &mut out {
                stay.workaround = true;
            }
            // The line accepts each reader that it can, so no item is left that it is for
            // (`spec/landed/migrate/WP-1146.md` §1).
            debug_assert!(!self.names_waived, "an item offers a line that the steps file has");
            if self.names_waived {
                return out;
            }
            out.insert(
                0,
                Resolution {
                    step: ClassWaiver::DIRECTIVE,
                    line: Some(format!(
                        "{} {} \"<reason>\"",
                        ClassWaiver::DIRECTIVE,
                        ClassWaiver::CLASS
                    )),
                    effect: "each string that the compiler makes from a name may change with the \
                         name, in every reader in which nothing else differs"
                        .into(),
                    ..Resolution::default()
                },
            );
            return out;
        }
        if cause.class == "search_budget" {
            out.push(Resolution {
                step: RERUN,
                effect: format!(
                    "the search goes on with a larger `--judge-rounds` than {}",
                    self.args.judge_rounds
                ),
                ..Resolution::default()
            });
        }
        if cause.class == "proof" {
            out.extend(renames);
        }
        for one in out.iter_mut().filter(|one| one.step != RERUN) {
            one.workaround = true;
        }
        if only_uncertified(cause.class, cause.equal) {
            let reason = "every row is equal on both sides and only not certified";
            out.push(Resolution {
                step: "waive",
                line: Some(format!("waive {} {} \"{reason}\"", cause.id, cause.evidence)),
                effect: "the item is accepted as it is, as long as its evidence is the same".into(),
                ..Resolution::default()
            });
        }
        out
    }

    /// WP-1134. The `stay` of each mover that the notes of an error name, behind the steps that
    /// the item has. One that is among them is not added again.
    pub fn add_noted(&self, cause: &Cause<'_>, steps: &mut Vec<Resolution>) {
        for side in &cause.noted {
            let stay = Resolution { workaround: true, ..self.stay(side) };
            if steps.iter().all(|step| step.line != stay.line) {
                steps.push(stay);
            }
        }
    }
}

/// Someone decides on such a line, so no file of a run proposes it.
fn is_waiver(of: &Resolution) -> bool {
    matches!(of.step, "waive" | ClassWaiver::DIRECTIVE)
}

/// The gaps that the entries of a list, or the readers of its run, meet.
pub(super) fn gaps<'a>(entries: impl Iterator<Item = &'a Resolution>, cxx20: bool) -> Value {
    let readers = (cxx20 && !RENAME_FRESH_NAME).then_some(FRESH_NAME);
    let ids: BTreeSet<_> = entries.filter_map(|r| r.needs).chain(readers).collect();
    let gaps = ids.into_iter().map(|id| {
        json_obj(vec![("id", Value::Str(id.into())), ("what", Value::Str(gap(id).into()))])
    });
    Value::Array(gaps.collect())
}

/// The line of the first resolution of each root that is not a waiver, once. An
/// entity has no second step beside its rename: its old name is gone then.
/// `given` is the text of the policy file.
pub(super) fn proposed<'a>(
    roots: impl Iterator<Item = &'a [Resolution]>,
    given: &str,
) -> Vec<String> {
    // As the policy reads it, so that a comment or a blank makes no second entry.
    let read = |line: &str| match Policy::parse(line) {
        Ok(one) => one.to_string().trim().to_owned(),
        Err(_) => line.split('#').next().unwrap_or_default().trim().to_owned(),
    };
    let mut seen: BTreeSet<String> = given.lines().map(read).collect();
    let mut names = BTreeMap::<&str, bool>::new();
    let mut lines = Vec::new();
    for resolutions in roots {
        let Some(first) = resolutions.iter().find(|r| !is_waiver(r)) else { continue };
        let Some(line) = &first.line else { continue };
        let renames = first.step == "rename";
        if let Some(name) = &first.of {
            match names.get(&**name) {
                Some(gone) if renames || *gone => continue,
                _ => names.insert(name, renames),
            };
        }
        if seen.insert(line.clone()) {
            lines.push(line.clone());
        }
    }
    lines
}

/// The lines of the policy file, then those that are proposed.
pub(super) fn next(given: &str, proposed: &str) -> String {
    let end = if given.is_empty() || given.ends_with('\n') { "" } else { "\n" };
    format!("{given}{end}{proposed}")
}

#[cfg(test)]
mod tests;
