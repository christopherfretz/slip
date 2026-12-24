//! Equal sums skip the differing-group walk. The spelling slot still
//! needs both images when the calls preserve the translation-unit digest.
use super::*;
use slip_model::spellings::Span;

#[derive(Clone, Copy)]
enum Calls {
    Three,
    PostOnly,
    Unused,
}

fn equal_sums(calls: Calls, drift: bool) -> Shard {
    let shard = equal_sums_beside(calls, drift, ("", &[]));
    assert_eq!(counter(&shard, "verify.groups.differing"), 0);
    shard
}

/// `beside` is source text that stands behind the overloads, and the edits
/// that the image makes in it.
fn equal_sums_beside(calls: Calls, drift: bool, beside: (&str, &[(&str, usize, &str)])) -> Shard {
    let (text, more) = beside;
    let body = match calls {
        Calls::Three => "CALL(1); CALL(1L); CALL(1.0);",
        Calls::PostOnly | Calls::Unused => "OLD(1);",
    };
    let source = format!(
        "namespace legacy {{ int f(int); int f(long); int f(double); }}
{text}#define CALL(x) legacy::f(x)
#define OLD(x) legacy::f(x)
void use() {{ {body} }}
"
    );
    let fx = Fx::new("equal-sums", &[("a.cpp", &source), ("z.h", "")]);
    let o = fx.observer("a.cpp", &[], 0);
    let mut map = MapTask::new().run(&fx.job(&o, Phase::Map, None)).unwrap();
    assert_eq!(map.outcome.status, Status::Ok);
    if drift {
        // Simulate a map that also read an empty header. Its disk bytes
        // still agree at the guards, but the new parse does not read it.
        map.inputs.as_mut().unwrap().push(FileRef {
            path: fx.path("z.h"),
            size: 0,
            content: content_digest(b""),
        });
    }
    map.validate().unwrap();
    fx.store.publish_shard(&fx.plan_id, Phase::Map, ROUND, &o.id, &map.to_bytes()).unwrap();
    let key = fx.pre_key(&o, "legacy::f(int)");
    let mut edits = vec![("namespace legacy", 0, lit("namespace acme"))];
    edits.extend(more.iter().map(|&(from, nth, to)| (from, nth, lit(to))));
    edits.push(("legacy::f", 0, spelled(0, "acme::f")));
    edits.push(("legacy::f", 1, lit("acme::f")));
    if matches!(calls, Calls::PostOnly) {
        edits.push(("OLD(1)", 0, lit("CALL(1)")));
    }
    let (image, id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
    let (shard, _) = fx.verify_overlay(&o, id, &image, ns_declared("acme", "legacy", vec![]));
    assert_eq!(shard.digests.as_ref().unwrap().tu, map.digests.unwrap().tu, "{:?}", shard.verdict);
    shard
}

fn counter(shard: &Shard, name: &str) -> u64 {
    shard.counters.iter().find(|c| c.name == name).unwrap().value
}

fn check_reparse(shard: &Shard, expected: u64) {
    assert_eq!(counter(shard, "verify.reparsed"), expected);
}

#[test]
fn wp549_equal_sums_match_each_overload_at_its_own_expansion() {
    let shard = equal_sums(Calls::Three, false);
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let slots = shard.spellings.as_ref().unwrap();
    assert_eq!(slots.seen, 1);
    assert!(slots.failed.is_empty(), "{slots:?}");
    assert_eq!(slots.held, [Span { first: 0, count: 1 }]);
    check_reparse(&shard, 1);
}

#[test]
fn wp549_equal_sums_refuse_a_post_only_expansion_even_when_the_witness_matches() {
    let shard = equal_sums(Calls::PostOnly, false);
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let slots = shard.spellings.as_ref().unwrap();
    assert!(slots.held.is_empty());
    let [failure] = slots.failed.as_slice() else { panic!("{slots:?}") };
    assert_eq!(failure.index, 0);
    assert!(
        failure.name.contains("a.cpp:") && failure.name.contains("missing before edit"),
        "{failure:?}"
    );
    check_reparse(&shard, 1);
}

#[test]
fn wp549_equal_sums_require_the_exact_pre_image_inputs() {
    let shard = equal_sums(Calls::Three, true);
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Unverifiable);
    assert_eq!(v.reason, "pre-image: macro expansion inputs no longer match the map");
    check_reparse(&shard, 1);
}

#[test]
fn wp549_equal_sums_skip_the_extra_parse_without_a_participating_expansion() {
    let shard = equal_sums(Calls::Unused, false);
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    check_reparse(&shard, 0);
}

/// verify.md §4.6 (WP-622): `hv` has C language linkage and two namespaces
/// declare it, so no digest holds the names of the two, and the sums are
/// equal. The image that leaves its declaration behind is refused all the
/// same, and the macro body has its answer from the same parse of the
/// original. The image that moves the declaration is verified.
#[test]
fn wp622_equal_sums_with_a_macro_body_and_a_c_function_of_two_namespaces() {
    let text = "namespace legacy { extern \"C\" int hv(int); }\n\
                namespace other { extern \"C\" int hv(int); }\n";
    for calls in [Calls::Three, Calls::PostOnly] {
        for (more, moved) in
            [(&[][..], false), (&[("namespace legacy", 1, "namespace acme")], true)]
        {
            let shard = equal_sums_beside(calls, false, (text, more));
            let verdict = shard.verdict.as_ref().unwrap();
            let changed: Vec<_> = verdict.findings.iter().map(|f| (f.kind, &*f.name)).collect();
            if moved {
                assert_eq!((verdict.kind, &*changed), (VerdictKind::Verified, &[][..]));
            } else {
                assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
                assert_eq!(changed, [(FindingKind::Changed, "legacy::hv(int)")]);
            }
            let slots = shard.spellings.as_ref().unwrap();
            if matches!(calls, Calls::PostOnly) {
                let [failure] = slots.failed.as_slice() else { panic!("{slots:?}") };
                assert!(failure.name.contains("missing before edit"), "{failure:?}");
            } else {
                assert_eq!(slots.held, [Span { first: 0, count: 1 }], "{slots:?}");
            }
            // The function's own group is compared though its sums are equal.
            assert_eq!(counter(&shard, "verify.groups.differing"), u64::from(!moved));
            check_reparse(&shard, 1);
        }
    }
}
