//! Section 71 (`fresh_name`) of a verify shard: what the front end's
//! records of the image say of the two names of a rename
//! (`spec/landed/verify/WP-948.md`).

use crate::keys::{KeyKind, Name, RuleTable};

/// The two names of one rename.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OneName<'a> {
    /// The old name and the new one.
    pub was: &'a str,
    pub now: &'a str,
    /// The renamed entity is a namespace (WP-998).
    pub namespace: bool,
}

/// The old and the new name when `rules` are those of one rename request:
/// each gives an entity of the same scope the same new identifier for the
/// same old one. An overload set has a rule for each of its entities.
///
/// The rule of a namespace counts only when the run is a rename request
/// (`rename_request`), and beside no rule of another kind: that of a migration
/// can look the same, and only the request tells the two apart.
pub fn one_new_name(rules: &RuleTable, rename_request: bool) -> Option<OneName<'_>> {
    let rules = rules.rules();
    let first = rules.first()?;
    // A rule leads from the image back to the source.
    let (Name::Identifier(now), Name::Identifier(was)) = (&first.name, &first.to_name) else {
        return None;
    };
    let namespace = first.kind == KeyKind::Namespace;
    if namespace && !rename_request {
        return None;
    }
    let one = rules.iter().all(|r| {
        (r.kind == KeyKind::Namespace) == namespace
            && r.parent == first.parent
            && r.to_parent == first.parent
            && r.name == first.name
            && r.to_name == first.to_name
    });
    if !one || was == now {
        return None;
    }
    let (was, now) = (std::str::from_utf8(was).ok()?, std::str::from_utf8(now).ok()?);
    Some(OneName { was, now, namespace })
}

/// The rules of one rename of a batch, told by its new name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewName<'a> {
    pub was: &'a str,
    pub now: &'a str,
    /// Whether they are what [`one_new_name`] takes.
    pub one_scope: bool,
    /// Their indices in the table.
    pub rules: Vec<usize>,
}

/// The rules of a batch of renames, by the new name and in its order: no two
/// renames of a batch have one new name. `None` when a rule gives or takes
/// something other than an identifier.
pub fn new_names(rules: &RuleTable) -> Option<Vec<NewName<'_>>> {
    let all = rules.rules();
    let mut groups = std::collections::BTreeMap::<&str, NewName<'_>>::new();
    for (i, r) in all.iter().enumerate() {
        let (Name::Identifier(now), Name::Identifier(was)) = (&r.name, &r.to_name) else {
            return None;
        };
        let (was, now) = (std::str::from_utf8(was).ok()?, std::str::from_utf8(now).ok()?);
        let new = || NewName { was, now, one_scope: true, rules: Vec::new() };
        let group = groups.entry(now).or_insert_with(new);
        let first = group.rules.first().map_or(r, |&k| &all[k]);
        group.one_scope &= r.kind != KeyKind::Namespace
            && r.parent == first.parent
            && r.to_parent == first.parent
            && was == group.was
            && was != now;
        group.rules.push(i);
    }
    Some(groups.into_values().collect())
}

/// What one condition came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FreshState {
    /// The records say that it holds.
    Holds,
    /// The records show a name that fails it.
    Fails,
    /// The front end has no record that answers it. It is never taken as
    /// held.
    Unknown,
}

impl FreshState {
    /// Every state, by its number in the section.
    pub const ALL: [FreshState; 3] = [FreshState::Holds, FreshState::Fails, FreshState::Unknown];

    /// Its word in the report and in the shard's JSON form.
    pub fn name(self) -> &'static str {
        match self {
            FreshState::Holds => "holds",
            FreshState::Fails => "fails",
            FreshState::Unknown => "unknown",
        }
    }

    /// Its number in the section.
    pub fn code(self) -> u64 {
        match self {
            FreshState::Holds => 0,
            FreshState::Fails => 1,
            FreshState::Unknown => 2,
        }
    }
}

/// One condition: its state and, unless it holds, why, with the first
/// written name that shows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FreshCondition {
    pub state: FreshState,
    /// Empty exactly when it holds.
    pub why: String,
    /// The name, as written; empty when the reason is no written name.
    pub name: String,
    /// The path of the file it is written in; empty when unknown.
    pub file: Vec<u8>,
    /// 1-based; 0 exactly when `file` is empty.
    pub line: u64,
    /// 1-based, in bytes; 0 exactly when `file` is empty.
    pub column: u64,
}

impl FreshCondition {
    /// It holds.
    pub fn holds() -> FreshCondition {
        FreshCondition::bare(FreshState::Holds, "", "")
    }

    /// It fails, or nothing answers it, for `why`, with `name` and no place.
    pub fn bare(state: FreshState, why: &str, name: &str) -> FreshCondition {
        FreshCondition {
            state,
            why: why.to_owned(),
            name: name.to_owned(),
            file: Vec::new(),
            line: 0,
            column: 0,
        }
    }

    /// Whether it holds.
    pub fn is_held(&self) -> bool {
        self.state == FreshState::Holds
    }
}

/// The section: the conditions of the fresh-name rule in one reader's parse
/// of the image, and the written names that it leaves out because no parser
/// received them, or only a token made of them, or because they are a feature
/// test's operand.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FreshName {
    /// How many findings of the reader are a key that both images have
    /// indeterminate and equal, for the causes `unaccounted substitution/...`
    /// alone; 0 when any other finding speaks against the reader.
    pub keys: u64,
    /// How many other findings it has beside them, each accepted by the tier
    /// (`spec/landed/verify/WP-1066.md`).
    pub beside: u64,
    /// The name before (A) and after (B).
    pub was: String,
    pub now: String,
    /// Every written B is a token of the rename, and its spelling checks held.
    pub n1: FreshCondition,
    /// Every written A is a non-dependent reference to a recorded entity, or
    /// a declaration outside every template. In the rename of a namespace a
    /// dependent A and a declaration in a template hold too (WP-998).
    pub n2: FreshCondition,
    /// The front end looks neither name up without a token.
    pub n3: FreshCondition,
    /// No A or B acts on the reader without an entry of the records, and
    /// the reader is one that the rule covers.
    pub records: FreshCondition,
    /// The tier accepts the findings beside `keys` as it does those of a
    /// reader that has no others, and no key differs. It fails with the
    /// finding that stops the reader, and `keys` is 0 then.
    pub others: FreshCondition,
    /// The A and B written in a conditional group that the reader skips.
    pub skipped_group: u64,
    /// Those in the body of a macro that the reader never expands.
    pub unexpanded_body: u64,
    /// Those in a macro argument that the expansion drops.
    pub dropped_argument: u64,
    /// Those that a macro makes a string of, and no directive reads it.
    pub stringized: u64,
    /// Those that the rename did not write and that a macro pastes to tokens
    /// of which none is A or B. One of both kinds counts in both.
    pub pasted: u64,
    /// Those that are the operand of a feature test (`__has_attribute(A)`) and
    /// that the rename did not write (WP-1079).
    pub feature_test: u64,
}

impl FreshName {
    /// The conditions with their words, in the order of the report.
    pub fn conditions(&self) -> [(&'static str, &FreshCondition); 5] {
        [
            ("n1", &self.n1),
            ("n2", &self.n2),
            ("n3", &self.n3),
            ("records", &self.records),
            ("others", &self.others),
        ]
    }

    /// Whether every condition on the two names holds: all but `others`.
    pub fn names_held(&self) -> bool {
        [&self.n1, &self.n2, &self.n3, &self.records].iter().all(|c| c.is_held())
    }

    /// Whether every condition holds.
    pub fn is_held(&self) -> bool {
        self.conditions().iter().all(|(_, c)| c.is_held())
    }

    /// Whether the section is one a worker writes: two names that differ,
    /// and every condition with a reason unless it holds, and with a place
    /// or none.
    pub(crate) fn fault(&self) -> Option<&'static str> {
        if self.was.is_empty() || self.now.is_empty() || self.was == self.now {
            return Some("was and now are not two names");
        }
        if self.keys == 0 && self.beside > 0 {
            return Some("findings beside no key");
        }
        if self.keys > 0 && !self.others.is_held() {
            return Some("keys beside a finding that stops the reader");
        }
        for (_, c) in self.conditions() {
            if c.is_held() != c.why.is_empty() {
                return Some("a condition that holds with a reason, or one that does not without");
            }
            if c.is_held() && !(c.name.is_empty() && c.file.is_empty()) {
                return Some("a condition that holds with a name");
            }
            if c.file.is_empty() != (c.line == 0) || (c.line == 0) != (c.column == 0) {
                return Some("a condition with a part of a place");
            }
        }
        None
    }
}
