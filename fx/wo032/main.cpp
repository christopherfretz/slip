).unwrap();
        assert_eq!(nv.found_in, FoundScope::Namespace(ns_alpha));

        // `U1` referenced inside `enum Unscoped { ..., U2 = U1 + 1 }` is in
        // enumeration scope; `alpha::U1` is found in `namespace alpha`;
        // `alpha::Unscoped::U1` and `alpha::Scoped::S1` are in `Enumeration`.
        let u1_refs: Vec<&DetailedRef> =
            refs.iter().filter(|r| span_text(u, src, r.name) == 