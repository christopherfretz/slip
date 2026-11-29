03 §7 hazard 4, 09 §6.2 R6a (i), R4: an unqualified call that found a
staying function (`legacy::dep_fn`) by ADL through a moving type (`legacy::Mine`)
fails R6a (i) post-image and is qualified to `legacy::dep_fn(m)` by R4.
Pre-image: read-only `legacy::dep_fn(const T&)`; owned `legacy::Mine`; global
`g()` invokes `dep_fn(m)` by ADL.
Post-image: `Mine` moves to `acme::Mine` and `dep_fn(m)` becomes `legacy::dep_fn(m)`.
Wrong edit: keeping `dep_fn(m)` unqualified fails to compile.
