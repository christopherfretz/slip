
/// Both readings pinned: does the block still wrap inside the nested opening?
#[test]
fn zze_q1_one_text_nested_ns_both_pinned() {
    let xi_n = ("x.h", "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n");
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &["-DV2"][..])];
    eprintln!("RAW zze_nested_both_pinned:\n{}", raw("zze_nested_both_pinned_raw", &[xi_n, a, b], &obs, "stay legacy::Y\nstay legacy::v2::Y\n"));
    let r = run("zze_nested_both_pinned", &[xi_n, a, b], &obs, "stay legacy::Y\nstay legacy::v2::Y\n");
    eprintln!("PROBE zze_nested_both_pinned:\n{}", r.summary());
}

/// Q4: a kind-3 fact written by the FR3 encoder (no `outside` list) read by FR4.
#[test]
fn zze_q4_fr3_members_bytes() {
    use slip_model::migrate::{MemberUnit, NamespaceOpening};
    let k = Digest([7u8; 32]);
    let f = MembersFact {
        openings: vec![NamespaceOpening {
            namespace_path: vec![b"legacy".to_vec()],
            is_inline: false,
            open_offset: 0,
            body_lo: 18,
            body_hi: 30,
            close_offset: 31,
            members: vec![MemberUnit { lo: 19, hi: 29, key: k }],
            barriers: Vec::new(),
            has_skipped_group: false,
            in_included_root: false,
        }],
        outside: Vec::new(),
    };
    let fr4 = f.to_bytes();
    assert_eq!(*fr4.last().unwrap(), 0, "empty outside list is one 0 byte");
    let fr3 = &fr4[..fr4.len() - 1];
    let r = MembersFact::from_bytes(fr3);
    eprintln!("PROBE zze_q4: FR3 bytes -> {r:?}");
    assert!(r.is_err());
}
