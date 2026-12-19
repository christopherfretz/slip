//! Review probe (slip PR 302, round 1): the built root is what the left-out
//! facts are read from. Replace each recorded built root of the
//! `__visit_result_t` keys with the key's canonical slot type (still a
//! root that is "not order-dependent"): read from that type, the unit must
//! show the canonical root's causes again. A reader that skips the
//! built root's left-out facts (rather than reading them) shows none, and
//! the PR's own `visit_result_alias_reads_the_built_root` cannot tell the
//! two apart (its "built" case asserts only that no `spelling/` cause is
//! left).

use super::*;

#[test]
fn zz_review272_built_root_facts_are_read() {
    let variant = std::fs::read_to_string("/usr/include/c++/14/variant")
        .expect("libstdc++ 14 headers missing at /usr/include/c++/14");
    assert!(variant.contains("using __visit_result_t"), "the shape this test needs");
    let src = "#include <variant>\n\
        struct Vis { int operator()(int) const { return 0; } };\n\
        int use() { std::variant<int> v; return std::visit(Vis{}, v); }\n";
    let name = "bindings in alias std::__detail::__variant::__visit_result_t";
    let canonical_as_built = |ast: &mut Ast| {
        let ids: Vec<_> = {
            let refs = &ast.written_refs;
            refs.subst_keys()
                .filter(|(id, k)| {
                    k.kind == SubstKind::Alias
                        && refs.subst_spelling(*id).is_some_and(|r| r.root.is_some())
                })
                .map(|(id, _)| id)
                .collect()
        };
        assert!(!ids.is_empty(), "the run built alias roots");
        for id in ids {
            let slots = ast.written_refs.subst_root(id).to_vec();
            let [slot] = slots.as_slice() else { panic!("one slot") };
            let q = slot.as_type().expect("a type slot");
            let mut r = *ast.written_refs.subst_spelling(id).unwrap();
            r.root = Some(q);
            ast.written_refs.set_subst_spelling(id, r);
        }
    };
    let (_scratch, out) = digest_main_with(
        "zz-visit-root-canonical-as-built",
        "c++17",
        false,
        src,
        Some(&canonical_as_built),
    );
    let keys: Vec<Digest> =
        out.names.iter().filter(|(_, n)| n.starts_with(name)).map(|(k, _)| *k).collect();
    assert!(!keys.is_empty(), "a unit named {name:?}");
    let causes: Vec<String> = out
        .causes
        .iter()
        .filter(|(k, _)| keys.contains(k))
        .map(|(_, c)| format!("{c}"))
        .collect();
    assert!(
        causes.iter().any(|c| c.contains("spelling/converted-argument")),
        "read from the record's root (here the canonical type), the unit keeps the canonical \
         root's cause: {causes:?}"
    );
}
