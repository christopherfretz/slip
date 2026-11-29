).unwrap();
        assert_eq!(lvar.found_in, FoundScope::Local(LocalScope::Lambda));

        let cap = refs.iter().find(|r| span_text(u, src, r.name) == 