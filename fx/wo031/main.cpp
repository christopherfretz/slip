).unwrap();
        assert_eq!(g.found_in, FoundScope::Namespace(tu));
        assert!(!g.found_in.is_local());
        assert_eq!(g.found_in.namespace(), Some(tu));

        let nv = refs.iter().find(|r| span_text(u, src, r.name) == 