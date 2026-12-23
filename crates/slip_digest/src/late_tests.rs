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
    /// Hold back the matches made before `apply_taints` (the test's switch,
    /// read by every walk on the thread).
    static HIDE: Cell<bool> = const { Cell::new(false) };
    /// How many times a walk ran again for a late match.
    static RERUNS: Cell<u32> = const { Cell::new(0) };
    /// Forget the skipped-group causes as soon as they are found, before
    /// any unit is written (WP-617).
    static FORGET: Cell<bool> = const { Cell::new(false) };
}

/// The walk has found its skipped-group causes and has written nothing.
pub(super) fn found(w: &mut Walk<'_>) {
    if FORGET.with(Cell::get) {
        w.owned_state.forget_pending();
    }
}

/// One walk's state (`Walk::late_test`): per walk, so that a walk run
/// inside another (a probe, `records::key_again`) neither sees nor clears
/// the outer walk's (WP-180 fix round 4, N-D4).
#[derive(Debug, Default)]
pub(crate) struct State {
    /// A match was held back.
    hidden: Cell<bool>,
    /// The walk is past `apply_taints`.
    late: Cell<bool>,
}

/// Whether `Walk::note_match` holds this match back.
pub(super) fn hide(w: &Walk<'_>) -> bool {
    if HIDE.with(Cell::get) && !w.late_test.late.get() {
        w.late_test.hidden.set(true);
        return true;
    }
    false
}

/// `apply_taints` is done: a match held back is made now, late.
pub(super) fn late(w: &Walk<'_>) {
    w.late_test.late.set(true);
    if w.late_test.hidden.replace(false) {
        w.note_match();
    }
}

/// The walk runs again with its pending causes forced.
pub(super) fn rerun() {
    RERUNS.with(|c| c.set(c.get() + 1));
}

mod tests {
    use std::collections::BTreeSet;

    use super::{FORGET, HIDE, RERUNS};
    use crate::{Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
    use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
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

    /// `main.cpp` (which defines `Y_H` and declares `legacy::T`) over
    /// read-only `dep/dep.h` (whose `#ifndef DEP_SKIP` is skipped by a
    /// macro derived from `Y_H`), parsed, for `f`.
    fn fixture(f: impl FnOnce(&Input<'_>, &ReadOnlyFiles)) {
        let files = [
            ("dep/extra.h", ""),
            (
                "dep/dep.h",
                "#ifdef Y_H\n#define DEP_SKIP 1\n#endif\n#ifndef DEP_SKIP\n\
                 #include \"dep/extra.h\"\n\
                 namespace depns { int off(); }\n#endif\nnamespace depns { void take(int); }\n",
            ),
            (
                "main.cpp",
                "#define Y_H 1\n#include \"dep/dep.h\"\n\
                 namespace legacy { struct T { int v; }; }\n\
                 int u(legacy::T* p) { return p->v; }\n",
            ),
        ];
        fixture_with(&files, &[], f);
    }

    fn fixture_with(
        files: &[(&str, &str)],
        defines: &[&str],
        f: impl FnOnce(&Input<'_>, &ReadOnlyFiles),
    ) {
        let snippet =
            slip_kiln::snippet::Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
        let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
        slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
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
            f(&input, &ro);
        })
        .expect("the snippet parses");
    }

    fn options<'a>(t: &'a RuleTable, ro: &'a ReadOnlyFiles) -> Options<'a> {
        Options {
            rules: t,
            read_only: ReadOnly::files(ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        }
    }

    /// The walks of the fixture under each table, with [`HIDE`] as `hide`;
    /// and the reruns.
    fn walks(tables: &[&RuleTable], hide: bool) -> (Vec<Output>, u32) {
        let mut outs = Vec::new();
        let mut reruns = 0;
        fixture(|input, ro| {
            HIDE.with(|c| c.set(hide));
            RERUNS.with(|c| c.set(0));
            for t in tables {
                outs.push(crate::digest(input, &options(t, ro)));
            }
            HIDE.with(|c| c.set(false));
            reruns = RERUNS.with(std::cell::Cell::get);
        });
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
        // WP-180 fix round 4, MF-D1: the cause the rule that matches
        // nothing drops is carried outside the digests, with its opener
        // (`#ifndef DEP_SKIP`, line 4); applied, or under the empty table,
        // nothing is.
        assert_eq!(o[0].ownership_pending, None);
        let pending = o[1].ownership_pending.as_ref().expect("the dropped cause is carried");
        let causes: Vec<String> = pending.causes.iter().map(ToString::to_string).collect();
        assert_eq!(causes, [format!("unsupported {SKIPPED}")]);
        let (file, line, column) = pending.opener.clone().expect("its opener");
        assert_eq!((String::from_utf8_lossy(&file).as_ref(), line, column), ("dep/dep.h", 4, 1));
        assert_eq!(o[2].ownership_pending, None);
        assert_eq!(o[1].digests, o[2].digests, "the digests are the empty table's");
    }

    /// Every unit of the output, its key and its digest.
    fn units(o: &Output) -> Vec<(slip_model::Digest, slip_model::Digest)> {
        let groups = o.digests.groups.iter();
        groups.flat_map(|g| g.units.as_ref().unwrap()).map(|u| (u.key, u.digest)).collect()
    }

    /// WP-617: the skipped-group causes are annotations. The same input with
    /// one of them and without it gives byte-equal digests, `<order>`'s
    /// included: without it because the walk forgets it before it writes a
    /// unit, and because the skipped group holds no inclusion. An input with
    /// the variables in another order gives another `<order>`, with the
    /// cause as without.
    #[test]
    fn wp617_a_skipped_group_cause_leaves_every_digest_as_it_is() {
        const GROUP: &str = "#include \"missing.h\"\n";
        let x = |g: &str| format!("#pragma once\n#if FLAG\n{g}#endif\n");
        let owned = |g: &str| format!("#ifndef OWN\n{g}#endif\n");
        let line = |g: &str| format!("#ifndef SWITCH\n{g}#endif\n");
        let through = "#include \"x.h\"\n".to_owned();
        let order =
            Key { kind: KeyKind::Order, parent: Parent::Root, name: Name::Order, disc: None };
        let order = order.id();
        let legacy = table("legacy");
        for (cause, x_h, dep_h) in [
            (
                "ownership/skipped-group-in-tainted-file",
                [x(GROUP), x("")],
                [through.clone(), through],
            ),
            (
                "ownership/skipped-group-reads-owned-macro",
                [x(""), x("")],
                [owned(GROUP), owned("")],
            ),
            ("kiln/skipped-include-rows", [x(""), x("")], [line(GROUP), line("")]),
        ] {
            let run = |text: usize, vars: &str, forget: bool| {
                let main = format!(
                    "#define FLAG 0\n#define OWN 1\n#include \"x.h\"\nint first();\n\
                     namespace legacy {{ int a = first(); }}\n#include \"dep/dep.h\"\n{vars}"
                );
                let files =
                    [("dep/dep.h", dep_h[text].as_str()), ("x.h", &x_h[text]), ("main.cpp", &main)];
                let mut out = None;
                fixture_with(&files, &["SWITCH"], |input, ro| {
                    FORGET.with(|c| c.set(forget));
                    out = Some(crate::digest(input, &options(&legacy, ro)));
                    FORGET.with(|c| c.set(false));
                });
                out.unwrap()
            };
            let one = "int b = first();\nint c = first();\n";
            let other = "int c = first();\nint b = first();\n";
            let with = run(0, one, false);
            let cause = format!("unsupported {cause}");
            assert!(slip_model::ownership::is_annotation(&cause));
            // The causes of `<order>`, and those of every other unit but its
            // operand unit, which repeats them.
            let causes = |o: &Output| -> (Vec<String>, BTreeSet<String>) {
                let of = |c: &[crate::Cause]| c.iter().map(ToString::to_string).collect::<Vec<_>>();
                let (own, rest): (Vec<_>, Vec<_>) =
                    o.all_causes.iter().partition(|(key, _)| *key == order);
                let own = own.iter().flat_map(|(_, c)| of(c)).collect();
                let other = |c: &String| *c != cause;
                (own, rest.iter().flat_map(|(_, c)| of(c)).filter(other).collect())
            };
            let (own, rest) = causes(&with);
            assert_eq!(own, std::slice::from_ref(&cause));
            for (how, without) in
                [("forgotten", run(0, one, true)), ("no group", run(1, one, false))]
            {
                assert_eq!(causes(&without), (vec![], rest.clone()), "{cause}, {how}");
                assert_eq!(units(&with), units(&without), "{cause}, {how}");
            }
            let of = |o: &Output| units(o).into_iter().find(|u| u.0 == order).unwrap().1;
            for forget in [false, true] {
                assert_ne!(of(&with), of(&run(0, other, forget)), "{cause}: reordered");
            }
        }
    }

    #[test]
    fn pending_groups_retain_each_opener_and_only_its_own_roots() {
        let dep = concat!(
            "#ifdef Y_H\n#define DERIVED 1\n#endif\n",
            "#ifndef DERIVED\n#include \"missing.h\"\n#endif\n",
            "#if FLAG\n#else\n#include \"missing.h\"\n#endif\n",
            "#ifndef SWITCH\n#include \"missing.h\"\n#endif\n",
            "#include EXTRA\n#include EXTRA\n",
        );
        let y = "#define Y_H 1";
        let flag = "#define FLAG \\\n  1";
        let extra = "#define EXTRA \"dep/extra.h\"";
        let main = format!("{y}\n{flag}\n{extra}\n#include \"dep/dep.h\"\nint use_it();\n");
        let files = [("dep/extra.h", ""), ("dep/dep.h", dep), ("main.cpp", main.as_str())];
        fixture_with(&files, &["SWITCH"], |input, ro| {
            let output = crate::digest(input, &options(&table("nowhere"), ro));
            let pending = output.ownership_pending.unwrap();
            let dep_path = b"dep/dep.h".to_vec();
            assert_eq!(pending.opener, Some((dep_path.clone(), 4, 1)));
            assert_eq!(pending.groups.len(), 5, "{pending:#?}");
            assert_eq!(pending.causes.len(), 2);
            for (group, (line, root)) in pending.groups.iter().zip([
                (4, Some(y)),
                (8, Some(flag)),
                (11, None),
                (14, Some(extra)),
                (15, Some(extra)),
            ]) {
                let offset = dep.split_inclusive('\n').take(line - 1).map(str::len).sum::<usize>();
                assert_eq!(group.opener, Some((dep_path.clone(), line as u64, 1, offset as u64)));
                assert_eq!(
                    group.directive_end,
                    Some((offset + dep[offset..].find('\n').unwrap()) as u64)
                );
                assert!(!group.unknown_definition);
                let expected = if let Some(root) = root {
                    let lo = main.find(root).unwrap();
                    assert_eq!(
                        group.definitions,
                        [(b"main.cpp".to_vec(), lo as u64, (lo + root.len()) as u64)]
                    );
                    SKIPPED
                } else {
                    assert!(group.definitions.is_empty());
                    "kiln/skipped-include-rows"
                };
                assert_eq!(group.causes.len(), 1);
                assert_eq!(group.causes[0].to_string(), format!("unsupported {expected}"));
            }
        });
    }

    #[test]
    fn pending_negative_read_has_no_owned_definition() {
        let dep = "#ifdef ABSENT\n#include \"missing.h\"\n#endif\n";
        let main = "#pragma push_macro(\"ABSENT\")\n#include \"dep/dep.h\"\nint use_it();\n";
        let files = [("dep/dep.h", dep), ("main.cpp", main)];
        fixture_with(&files, &[], |input, ro| {
            let output = crate::digest(input, &options(&table("nowhere"), ro));
            let pending = output.ownership_pending.unwrap();
            assert_eq!(pending.groups.len(), 1);
            let group = &pending.groups[0];
            assert_eq!(group.opener, Some((b"dep/dep.h".to_vec(), 1, 1, 0)));
            assert!(group.definitions.is_empty());
            assert!(!group.unknown_definition);
        });
    }

    #[test]
    fn pending_keeps_each_tainted_opener_with_its_own_inputs() {
        let x = concat!(
            "#pragma once\n",
            "#if FLAG\n#include \"missing.h\"\n#endif\n",
            "#if ABSENT\n#include \"missing.h\"\n#endif\n",
        );
        let dep = "#include \"x.h\"\n";
        let main = "#define FLAG 0\n#include \"x.h\"\n#include \"dep/dep.h\"\nint use_it();\n";
        let files = [("dep/dep.h", dep), ("x.h", x), ("main.cpp", main)];
        fixture_with(&files, &[], |input, ro| {
            let output = crate::digest(input, &options(&table("nowhere"), ro));
            let pending = output.ownership_pending.unwrap();
            assert_eq!(pending.groups.len(), 2);
            assert_eq!(pending.opener, Some((b"x.h".to_vec(), 2, 1)));
            for (group, line) in pending.groups.iter().zip([2, 5]) {
                assert_eq!(group.opener.as_ref().unwrap().1, line);
                assert_eq!(
                    group.causes,
                    [crate::Cause::Unsupported("ownership/skipped-group-in-tainted-file")]
                );
            }
            assert_eq!(pending.groups[0].definitions, [(b"main.cpp".to_vec(), 0, 14)]);
            assert!(pending.groups[1].definitions.is_empty());
        });
    }

    #[test]
    fn pending_unplaced_definition_is_distinct_from_no_definition() {
        fixture(|input, ro| {
            let mut inc = input.inclusions.unwrap().clone();
            let def = inc
                .stream
                .defs
                .iter_mut()
                .find(|d| inc.stream.name_strs[d.name as usize].as_ref() == "Y_H")
                .unwrap();
            def.directive.1 = slip_kiln::kiln::source::Loc::INVALID;
            let input = Input { inclusions: Some(&inc), ..*input };
            let output = crate::digest(&input, &options(&table("nowhere"), ro));
            let pending = output.ownership_pending.unwrap();
            assert_eq!(pending.groups.len(), 1);
            assert!(pending.groups[0].unknown_definition);
            assert!(pending.groups[0].definitions.is_empty());
        });
    }

    /// SF-D2: a first match after the decision fails the walk, in release
    /// builds as in debug ones (`assert!`, not `debug_assert!`): here in
    /// the caller's closure of `run_decided`, the window the decision
    /// leaves.
    #[test]
    #[should_panic(expected = "walk/late-first-match")]
    fn wp180_fr4_a_first_match_after_the_decision_fails_closed() {
        let none = table("nowhere");
        fixture(|input, ro| {
            let key = Key {
                kind: KeyKind::Namespace,
                parent: Parent::Root,
                name: Name::Identifier(b"nowhere".to_vec()),
                disc: None,
            };
            super::super::run_decided(
                input,
                &options(&none, ro),
                &[],
                None,
                None,
                false,
                false,
                false,
                |w, _, _| {
                    w.note_key(&key);
                },
            );
        });
    }

    /// A match after the decision by a walk that matched before it is no
    /// first match: no failure.
    #[test]
    fn wp180_fr4_a_later_match_after_an_early_one_is_fine() {
        let legacy = table("legacy");
        fixture(|input, ro| {
            let key = Key {
                kind: KeyKind::Namespace,
                parent: Parent::Root,
                name: Name::Identifier(b"legacy".to_vec()),
                disc: None,
            };
            let o = super::super::run_decided(
                input,
                &options(&legacy, ro),
                &[],
                None,
                None,
                false,
                false,
                false,
                |w, _, o| {
                    w.note_key(&key);
                    o
                },
            );
            assert!(refused(&o));
        });
    }

    /// N-D4: the late-test state is the walk's own. A walk made inside
    /// another, while the outer one holds a match back, neither makes the
    /// outer's match nor clears it; the outer makes it at its own
    /// `apply_taints`.
    #[test]
    fn wp180_fr4_a_nested_walk_keeps_its_own_late_state() {
        let legacy = table("legacy");
        fixture(|input, _| {
            HIDE.with(|c| c.set(true));
            let outer = super::super::Walk::new(input, &legacy);
            outer.note_match();
            assert!(!outer.rule_matched.get(), "held back");
            {
                let inner = super::super::Walk::new(input, &legacy);
                super::late(&inner);
                assert!(!inner.rule_matched.get(), "the inner walk held nothing back");
                assert!(!outer.rule_matched.get(), "nor made the outer's match");
                inner.note_match();
                assert!(inner.rule_matched.get(), "past its apply_taints, it matches");
            }
            super::late(&outer);
            HIDE.with(|c| c.set(false));
            assert!(outer.rule_matched.get(), "the outer walk makes its held match");
        });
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
