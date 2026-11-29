, src, |u| {
        let refs = all_written_refs(u);

        let tp = refs.iter().find(|r| span_text(u, src, r.name) == 