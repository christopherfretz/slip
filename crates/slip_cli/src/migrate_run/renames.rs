//! WP-952. The `rename` lines of the steps file: whether each was done, by what the
//! survey recorded of the owned files (`spec/landed/migrate/WP-952.md` §2). Nothing is
//! renamed here. What no record shows is `not checkable`, and never checked.
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};

use slip_apply::Blobs as _;
use slip_exec::store::Store;
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::migrate::{
    DestinationFact, DestinationKind, FACT_KIND_DESTINATION, FACT_KIND_MEMBERS, FACT_KIND_READING,
    FACT_KIND_ROOT_ENTITIES, FactBlob, MembersFact, MigrateRule, ReadingFact, RenameKind,
    RenameStep, RootEntitiesFact,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard, Status};

use super::{Failure, Result};
use crate::args::{self, Invocation, MigrateRunArgs, PlanSource};
use crate::transform::store::StoreBlobs;

/// The components of a qualified name. One without a name is empty.
type Path = Vec<String>;

/// The names that the owned files declare under `--from`.
#[derive(Debug, Default)]
pub(super) struct Declared {
    seen: BTreeSet<Digest>,
    /// Without a kind for a unit that has no key.
    names: BTreeSet<(Path, Option<KeyKind>)>,
    /// The inline ones of the namespaces, which a name can leave out.
    inline: BTreeSet<Path>,
    /// What has C linkage: `slip rename` refuses it.
    linkage: BTreeSet<Path>,
    /// The readers of which there is a record.
    read: usize,
    /// The files that declare what has the name, a namespace excepted.
    places: BTreeSet<(Path, Vec<u8>)>,
    /// The files with an indeterminate unit. A member of a class can have no key, and
    /// then no fact has its name, but the unit of the class is indeterminate.
    indeterminate: BTreeSet<Vec<u8>>,
    /// How much of `--to` is a namespace already.
    depth: u64,
}

/// How many leading parts of `--to` name a namespace that the file of `blob` declares.
pub(super) fn destination_depth(
    blob: &FactBlob,
) -> std::result::Result<u64, slip_model::wire::Error> {
    let Some(row) = blob.row(FACT_KIND_DESTINATION) else { return Ok(0) };
    let decls = DestinationFact::from_bytes(row)?.decls;
    let space = [DestinationKind::Namespace, DestinationKind::InlineNamespace];
    let spaces = decls.iter().filter(|decl| space.contains(&decl.kind));
    Ok(spaces.map(|decl| decl.depth).max().unwrap_or(0))
}

impl Declared {
    /// Takes the facts of one reader's source.
    pub fn observe(&mut self, store: &Store, files: &Ownership, shard: &Shard) -> Result<()> {
        let Some(facts) = shard.facts.as_ref().filter(|_| shard.outcome.status == Status::Ok)
        else {
            return Ok(());
        };
        self.read += 1;
        let groups = shard.digests.iter().flat_map(|digests| &digests.groups);
        let groups = groups.filter(|group| group.indeterminate > 0);
        self.indeterminate.extend(groups.map(|group| group.file.clone()));
        for &id in &facts.blobs {
            if !self.seen.insert(id) {
                continue;
            }
            let bytes = StoreBlobs(store).get(id).map_err(|e| Failure::Input(e.to_string()))?;
            self.add(files, &bytes).map_err(|e| Failure::Input(e.to_string()))?;
        }
        Ok(())
    }

    fn add(
        &mut self,
        files: &Ownership,
        bytes: &[u8],
    ) -> std::result::Result<(), slip_model::wire::Error> {
        let blob = FactBlob::from_bytes(bytes)?;
        self.depth = self.depth.max(destination_depth(&blob)?);
        if !files.is_owned(&blob.file) {
            return Ok(());
        }
        if let Some(row) = blob.row(FACT_KIND_ROOT_ENTITIES) {
            for e in RootEntitiesFact::from_bytes(row)?.entities {
                let ident = String::from_utf8_lossy(&e.ident).into_owned();
                let path = within(&e.namespace_path, &e.name, ident);
                let (parent, name) = (Parent::CLinkage, Name::Identifier(e.ident.clone()));
                if e.key == (Key { kind: e.kind, parent, name, disc: None }).id() {
                    self.linkage.insert(path.clone());
                }
                self.places.insert((path.clone(), blob.file.clone()));
                self.names.insert((path, Some(e.kind)));
            }
        }
        if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
            let openings = MembersFact::from_bytes(row)?.openings;
            for unit in openings.iter().flat_map(|opening| &opening.unkeyed) {
                self.names.insert((parts(&unit.name), None));
            }
        }
        if let Some(row) = blob.row(FACT_KIND_READING) {
            let fact = ReadingFact::from_bytes(row)?;
            for role in fact.instances.iter().flat_map(|instance| &instance.roles) {
                let at = usize::try_from(role.path).ok().and_then(|at| fact.paths.get(at));
                let Some(path) = at.map(|path| spaces(path)) else { continue };
                if role.inline {
                    self.inline.insert(path.clone());
                }
                self.names.insert((path, Some(KeyKind::Namespace)));
            }
        }
        Ok(())
    }

    /// Whether `wanted` names what is declared at `path`: it can leave out a
    /// namespace that is inline or unnamed.
    fn is(&self, path: &[String], wanted: &[&str], at: usize) -> bool {
        let Some((part, rest)) = path.get(at).zip(wanted.first()) else {
            return at == path.len() && wanted.is_empty();
        };
        if !part.is_empty() && part == rest && self.is(path, &wanted[1..], at + 1) {
            return true;
        }
        let open = part.is_empty() || self.inline.contains(&path[..=at]);
        open && at + 1 < path.len() && self.is(path, wanted, at + 1)
    }

    fn find<'a>(
        &'a self,
        wanted: &'a [&'a str],
    ) -> impl Iterator<Item = (&'a Path, Option<KeyKind>)> {
        let all = self.names.iter().filter(|(path, _)| self.is(path, wanted, 0));
        all.map(|(path, kind)| (path, *kind))
    }

    /// The error for the first of `steps` that was not done, or of which the records
    /// of all the `readers` do not tell. `unread` of these are listed as refused by the
    /// extract (WP-1007): a step is checked for the others, and what none of them declares
    /// can be a name of a refused one.
    pub fn check(
        &self,
        steps: &[RenameStep],
        (readers, unread): (usize, usize),
        rule: &MigrateRule,
        a: &MigrateRunArgs,
    ) -> Result<()> {
        for step in steps {
            let why = if self.read + unread < readers {
                let lost = readers - unread - self.read;
                Err(format!("not checkable: no declaration of {lost} reader(s) is recorded"))
            } else {
                self.done(step, unread > 0, rule, a)
            };
            why.map_err(|why| {
                let line = step.line;
                Failure::Input(format!(
                    "migrate run: `rename` in line {line} of the steps file is {why}"
                ))
            })?;
        }
        Ok(())
    }

    fn done(
        &self,
        step: &RenameStep,
        unread: bool,
        rule: &MigrateRule,
        a: &MigrateRunArgs,
    ) -> std::result::Result<(), String> {
        let old: Vec<&str> = step.from.split("::").collect();
        let scope = &old[..old.len() - 1];
        let mut new = scope.to_vec();
        new.push(&step.to);
        let from = &rule.from;
        if scope.len() < from.len() || from.iter().zip(scope).any(|(a, b)| a != b.as_bytes()) {
            return Err(format!(
                "not checkable: `{}` is not in the namespace of `--from`, and elsewhere no \
                 enumerator, no member and no function or variable with C linkage is recorded",
                step.from
            ));
        }
        if step.kind.is_none() && self.has_data_members(scope) {
            return Err(format!(
                "not checkable: `{}` can be a data member, and no data member is recorded; a \
                 line that ends with `class`, `function`, `variable` or `enum` is checked",
                step.from
            ));
        }
        let asked = |kind: Option<KeyKind>| match (step.kind, kind) {
            (Some(asked), Some(kind)) => asked.has(kind) || follows(kind),
            _ => true,
        };
        let there: Vec<_> = self.find(&old).filter(|(_, kind)| asked(*kind)).collect();
        if !there.is_empty() {
            let todo = if there.iter().any(|(path, _)| self.linkage.contains(*path)) {
                needs("name with C linkage")
            } else {
                self.todo(step, &there, a)
            };
            return Err(format!("not applied: `{}` is still there; {todo}", step.from));
        }
        if self.lacks_members(scope) {
            return Err(format!(
                "not checkable: a file that declares `{}` has a declaration whose digest is \
                 indeterminate, and `{}` can be a member without a record",
                scope.join("::"),
                step.from
            ));
        }
        let is_new = |kind: Option<KeyKind>| asked(kind) && !kind.is_some_and(follows);
        if unread || self.find(&new).any(|(_, kind)| is_new(kind)) {
            return Ok(());
        }
        let kind = step.kind.map(RenameKind::name);
        let todo = match kind.filter(|kind| self.command(step, &step.from, Some(kind), a).is_none())
        {
            Some(kind) => needs(kind),
            None => format!("nothing is called `{}` that a command could rename", step.from),
        };
        Err(format!("not applied: there is no `{}`; {todo}", new.join("::")))
    }

    /// What the message says to do with the entities `there`, which still have the old name.
    fn todo(
        &self,
        step: &RenameStep,
        there: &[(&Path, Option<KeyKind>)],
        a: &MigrateRunArgs,
    ) -> String {
        let paths: BTreeSet<_> = there.iter().map(|(path, _)| *path).collect();
        let mut kinds: BTreeSet<_> = there.iter().map(|(_, kind)| *kind).collect();
        if kinds.iter().any(|kind| !kind.is_some_and(follows)) {
            kinds.retain(|kind| !kind.is_some_and(follows));
        }
        for kind in kinds {
            let Some(kind) = kind else {
                return "no record shows its kind, so there is no command".into();
            };
            // Its command is of a class that is no template.
            if kind == KeyKind::ClassTemplate {
                return needs("class template");
            }
            let line = RenameKind::ALL.into_iter().find(|of| of.has(kind));
            let word = line.map_or(kind.name(), RenameKind::name);
            if self.command(step, &step.from, Some(word), a).is_none() {
                return needs(word);
            }
        }
        let one =
            paths.first().filter(|path| paths.len() == 1 && path.iter().all(|p| !p.is_empty()));
        let Some(path) = one else {
            return "no name of a command is that of this entity alone, for it is in an unnamed \
                    namespace or in more than one scope"
                .into();
        };
        // Without a kind the command asks for no namespace (WP-998) and no enumeration
        // (WP-1065).
        let has = |of: RenameKind| there.iter().any(|(_, kind)| kind.is_some_and(|k| of.has(k)));
        let alone = |kind: &RenameKind| kind.by_its_word_alone() && has(*kind);
        let kind = step.kind.or(RenameKind::ALL.into_iter().find(alone));
        let written = self.command(step, &path.join("::"), kind.map(RenameKind::name), a);
        written.map_or_else(|| needs("name"), |command| format!("run\n{command}"))
    }

    /// The command that renames `from`, a `kind`. None if the parser of `slip rename` does
    /// not take it.
    fn command(
        &self,
        step: &RenameStep,
        from: &str,
        kind: Option<&str>,
        a: &MigrateRunArgs,
    ) -> Option<String> {
        let (words, command) = rename_command(a, self.depth, (from, &step.to, kind))?;
        matches!(args::parse(&words), Ok(Invocation::Rename(_))).then_some(command)
    }

    /// Whether `scope` is a class that can have a member that no fact has.
    fn lacks_members(&self, scope: &[&str]) -> bool {
        self.find(scope).any(|(path, kind)| {
            let mut files = self.places.iter().filter(|(at, _)| at == path);
            kind.is_none() || files.any(|(_, file)| self.indeterminate.contains(file))
        })
    }

    fn has_data_members(&self, scope: &[&str]) -> bool {
        // The members of an anonymous union have names in the scope around it.
        let around = |path: &Path| {
            let union = path.last().is_some_and(|ident| ident.contains("(anonymous "));
            union && self.is(&path[..path.len() - 1], scope, 0)
        };
        self.names.iter().any(|(path, _)| around(path))
            || self.find(scope).any(|(_, kind)| {
                kind.is_none_or(|kind| {
                    follows(kind)
                        || matches!(
                            kind,
                            KeyKind::Class
                                | KeyKind::ClassTemplate
                                | KeyKind::Alias
                                | KeyKind::AliasTemplate
                        )
                })
            })
    }
}

/// Whether an entity of this kind has the name of another one, a template.
fn follows(kind: KeyKind) -> bool {
    matches!(
        kind,
        KeyKind::Specialisation
            | KeyKind::PartialSpecialisation
            | KeyKind::ExplicitInstantiation
            | KeyKind::DeductionGuide
    )
}

/// A namespace path as the survey writes it, with an empty part for an unnamed one.
fn spaces(path: &[Vec<u8>]) -> Path {
    let part = |part: &Vec<u8>| {
        if part.starts_with(b"(") {
            String::new()
        } else {
            String::from_utf8_lossy(part).into_owned()
        }
    };
    path.iter().map(part).collect()
}

/// The parts of a name as a report writes it, without parameters and arguments. A part
/// that has no name is empty.
fn parts(name: &str) -> Path {
    let (mut out, mut part) = (Path::new(), String::new());
    let (mut depth, mut cut, mut rest) = (0_usize, false, name);
    while let Some(c) = rest.chars().next() {
        if depth == 0 && rest.starts_with("::") {
            out.push(std::mem::take(&mut part));
            cut = false;
            rest = &rest[2..];
            continue;
        }
        match c {
            '<' | '(' | '[' | '{' => (depth, cut) = (depth + 1, true),
            '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if !cut => part.push(c),
            _ => {}
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push(part);
    out
}

/// The path of the entity `ident` in the namespace `path`, which a report calls `name`:
/// that has its classes, and can leave out a namespace.
fn within(path: &[Vec<u8>], name: &str, ident: String) -> Path {
    let mut out = spaces(path);
    let mut classes = parts(name);
    classes.pop();
    let named = out.iter().fold(0, |at, space| at + usize::from(classes.get(at) == Some(space)));
    out.extend(classes.drain(named..));
    out.push(ident);
    out
}

fn needs(kind: &str) -> String {
    format!("needs: rename-kind (`slip rename` takes no {kind})")
}

/// THE COMMAND LINE of a rename with the run's own database, files and store.
/// None if a word of it is not text. The paths are absolute, so it runs in any
/// directory. The list and the check of a `rename` line both print it. `depth` is the
/// [`destination_depth`] of the whole run.
pub(super) fn rename_command(
    a: &MigrateRunArgs,
    depth: u64,
    (from, to, kind): (&str, &str, Option<&str>),
) -> Option<(Vec<OsString>, String)> {
    let mut words: Vec<OsString> = Vec::new();
    let whole =
        |path: &std::path::Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut add = |option: &str, value: OsString| words.extend([option.into(), value]);
    add("--from", from.into());
    add("--to", to.into());
    if let Some(kind) = kind {
        add("--kind", kind.into());
    }
    // The new name is free where the migration takes the entity, too. `slip rename`
    // refuses a namespace that nothing declares, and in such a one every name is free.
    if a.to.to_str().is_some_and(|to| to.split("::").count() as u64 == depth) {
        add("--free-in", a.to.clone());
    }
    match &a.source {
        PlanSource::Plan(plan) => {
            let file = std::path::Path::new(plan);
            add("--plan", if file.exists() { whole(file).into() } else { plan.clone() });
        }
        PlanSource::Db(dbs) => {
            for db in dbs {
                let mut value = OsString::new();
                if let Some(name) = &db.name {
                    value.push(name);
                    value.push("=");
                }
                value.push(whole(&db.path));
                add("--db", value);
            }
        }
    }
    let files = [("--owned", &a.owned), ("--readonly", &a.readonly)];
    for (option, paths) in files {
        for path in paths {
            add(option, whole(path).into());
        }
    }
    add("--store", whole(&a.run.store).into());
    let run = &a.run;
    let jobs = run.jobs.map(|n| n as u64);
    for (option, value) in [
        ("-j", jobs),
        ("--memory", run.memory),
        ("--observer-memory", run.observer_memory),
        ("--observer-timeout", run.observer_timeout),
        ("--estimate-base", run.estimate_base),
        ("--estimate-per-byte", run.estimate_per_byte),
        ("--worker-jobs", Some(run.worker_jobs).filter(|n| *n != args::DEFAULT_WORKER_JOBS)),
        ("--worker-stack", Some(run.worker_stack).filter(|n| *n != args::DEFAULT_WORKER_STACK)),
    ] {
        if let Some(value) = value {
            add(option, value.to_string().into());
        }
    }
    words.insert(0, "rename".into());
    words.push("--write".into());
    let quoted: Option<Vec<_>> = words.iter().map(|word| quoted(word)).collect();
    Some((words, format!("slip {}", quoted?.join(" "))))
}

/// `word` as a POSIX shell reads it back. None if it is not text, or has a line's
/// end in it.
fn quoted(word: &OsStr) -> Option<String> {
    let text = word.to_str().filter(|text| !text.contains(['\n', '\r', '\0']))?;
    let bare = |b: u8| b.is_ascii_alphanumeric() || b"_-./:=,+@%".contains(&b);
    if !text.is_empty() && text.bytes().all(bare) {
        return Some(text.into());
    }
    Some(format!("'{}'", text.replace('\'', r"'\''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp952_a_word_of_the_command_is_one_word_for_a_shell() {
        for (word, want) in [
            ("/a/b-1.json", "/a/b-1.json"),
            ("a=/b", "a=/b"),
            ("", "''"),
            ("/a b", "'/a b'"),
            ("it's $(x)", "'it'\\''s $(x)'"),
        ] {
            assert_eq!(quoted(OsStr::new(word)).as_deref(), Some(want));
        }
    }

    #[test]
    fn wp952_the_parts_of_a_name_are_without_its_parameters() {
        for (name, want) in [
            ("old::f(std::size_t)", &["old", "f"][..]),
            ("old::S<a::B<int>>::m() const", &["old", "S", "m"]),
            ("old::(anonymous namespace)::x", &["old", "", "x"]),
            ("x", &["x"]),
        ] {
            assert_eq!(parts(name), want, "{name}");
        }
    }

    #[test]
    fn wp952_a_name_can_leave_out_an_inline_or_unnamed_namespace() {
        let path = |parts: &[&str]| parts.iter().map(|&p| p.to_owned()).collect::<Path>();
        let inline = BTreeSet::from([path(&["old", "v1"])]);
        let all = Declared { inline, ..Declared::default() };
        let is = |at: &[&str], wanted: &[&str]| all.is(&path(at), wanted, 0);
        for wanted in [&["old", "v1", "f"][..], &["old", "f"]] {
            assert!(is(&["old", "v1", "f"], wanted), "{wanted:?}");
        }
        assert!(is(&["old", "", "f"], &["old", "f"]));
        // The namespace itself has a name to leave.
        assert!(!is(&["old", "v1"], &["old"]));
        for wanted in [&["old", "v2", "f"][..], &["old", "v2"], &["f"], &["old", "v2", "f", "g"]] {
            assert!(!is(&["old", "v2", "S", "f"], wanted), "{wanted:?}");
        }
    }

    #[test]
    fn wp952_the_classes_of_a_name_follow_its_namespaces() {
        let space = [b"old".to_vec(), b"(anonymous)".to_vec(), b"v1".to_vec()];
        for name in ["old::(anonymous namespace)::v1::S::m()", "old::v1::S::m()", "old::S::m()"] {
            assert_eq!(within(&space, name, "m".into()), ["old", "", "v1", "S", "m"], "{name}");
        }
    }
}
