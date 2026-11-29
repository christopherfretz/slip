//! The deferral of the skipped-group causes of `<order>` (WP-180 fix
//! round 3, `walk::run_decided`; `spec/digest.md` §3.4), at its fallback:
//! a rule that matches a key of the translation unit only after
//! `units::apply_taints`. No source of the suites reaches that order (the
//! late routes key entities and namespaces whose own keys the write queue
//! formed and noted first), so the test makes it: with [`HIDE`] set, every
//! match before `apply_taints` is held back and noted at its end, as a
//! match by a view unit, an alternate or the own lists would be. The
//! answer must be the one the walk gives when the rule matched early.

use std::cell::Cell;

use super::Walk;

thread_local! {
    /// Hold back the matches made before `apply_taints`.
    static HIDE: Cell<bool> = const { Cell::new(false) };
    /// A match was held back.
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// The walk is past `apply_taints`.
    static LATE: Cell<bool> = const { Cell::new(false) };
    /// How many times a walk ran again for a late match.
    static RERUNS: Cell<u32> = const { Cell::new(0) };
}

/// A walk starts.
pub(super) fn start() {
    LATE.with(|c| c.set(false));
    HIDDEN.with(|c| c.set(false));
}

/// Whether `Walk::note_match` holds this match back.
pub(super) fn hide(_w: &Walk<'_>) -> bool {
    if HIDE.with(Cell::get) && !LATE.with(Cell::get) {
        HIDDEN.with(|c| c.set(true));
        return true;
    }
    false
}

/// `apply_taints` is done: a match held back is made now, late.
pub(super) fn late(w: &Walk<'_>) {
    LATE.with(|c| c.set(true));
    if HIDDEN.with(|c| c.replace(false)) {
        w.note_match();
    }
}

/// The walk runs again with its pending causes forced.
pub(super) fn rerun() {
    RERUNS.with(|c| c.set(c.get() + 1));
}

mod tests {
    use super::{HIDE, RERUNS};
    use crate::{Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
    use slip_model::transform::Ownership;

    const SKIPPED: &str = "ownership/skipped-group-reads-owned-macro";

    /// A namespace rule `from => ::acme`.
    fn table(from: &str) -> RuleTable {
        RuleTable::new(vec![Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(from.as_bytes().to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"acme".to_vec()),
        }])
        .unwrap()
    }

    /// The walks of `main.cpp` (which defines `Y_H` and declares
    /// `legacy::T`) over read-only `dep/dep.h` (whose `#ifndef DEP_SKIP`
    /// is skipped by a macro derived from `Y_H`), under each table, with
    /// [`HIDE`] as `hide`; and the reruns.
    fn walks(tables: &[&RuleTable], hide: bool) -> (Vec<Output>, u32) {
        let files = [
            (
                "dep/dep.h",
                "#ifdef Y_H\n#define DEP_SKIP 1\n#endif\n#ifndef DEP_SKIP\n\
                 namespace depns { int off(); }\n#endif\nnamespace depns { void take(int); }\n",
            ),
            (
                "main.cpp",
                "#define Y_H 1\n#include \"dep/dep.h\"\n\
                 namespace legacy { struct T { int v; }; }\n\
                 int u(legacy::T* p) { return p->v; }\n",
            ),
        ];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let mut outs = Vec::new();
        let mut reruns = 0;
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "parse errors");
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let o = Ownership {
                owned: vec![b"/t".to_vec()],
                readonly: vec![b"/t/dep/dep.h".to_vec()],
                rebuilt: Vec::new(),
            };
            let subject = |f| {
                let s = path(f);
                if s.is_empty() { s } else { [b"/t/".as_slice(), &s].concat() }
            };
            let ro = ReadOnlyFiles::new(Some(&o), input.sm, &subject);
            HIDE.with(|c| c.set(hide));
            RERUNS.with(|c| c.set(0));
            for t in tables {
                outs.push(crate::digest(
                    &input,
                    &Options {
                        rules: t,
                        read_only: ReadOnly::files(&ro),
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        owned_lists: false,
                    },
                ));
            }
            HIDE.with(|c| c.set(false));
            reruns = RERUNS.with(std::cell::Cell::get);
        })
        .expect("the snippet parses");
        (outs, reruns)
    }

    fn refused(o: &Output) -> bool {
        o.causes.iter().any(|(_, c)| c.to_string().contains(SKIPPED))
    }

    /// A rule that matches early refuses; one that matches nothing gives
    /// the walk under the empty table, causes and opener included.
    #[test]
    fn wp180_fr3_pending_causes_follow_a_match() {
        let (legacy, none, empty) = (table("legacy"), table("nowhere"), RuleTable::empty());
        let (o, reruns) = walks(&[&legacy, &none, &empty], false);
        assert!(refused(&o[0]), "a matching rule refuses: {:?}", o[0].causes);
        assert!(o[0].skipped_group_opener.is_some());
        assert!(!refused(&o[1]), "a rule that matches nothing: {:?}", o[1].causes);
        assert_eq!(o[1].causes, o[2].causes);
        assert_eq!(o[1].skipped_group_opener, None);
        assert_eq!(reruns, 0);
    }

    /// The coordinator's variant (a): the rule's only match comes after
    /// `apply_taints`; the walk runs again and gives the early answer.
    #[test]
    fn wp180_fr3_a_late_match_still_refuses() {
        let legacy = table("legacy");
        let (early, _) = walks(&[&legacy], false);
        let (late, reruns) = walks(&[&legacy], true);
        assert_eq!(reruns, 1, "the late match makes the walk run again");
        assert!(refused(&late[0]), "a late match refuses: {:?}", late[0].causes);
        assert_eq!(late[0], early[0], "the late answer is the early one");
    }
}
