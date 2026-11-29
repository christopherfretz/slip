03 §7 hazard 7, 09 §4 S1, §5.1 M3, §6.2 R4: an explicit specialisation of a
dependency's template written inside an owned `namespace legacy` block stays in
`legacy` (S1) and is wrapped by M3, while its template argument moves to `acme`.
Pre-image: read-only `legacy::Traits<T>`; owned `Mine`, `Traits<Mine>`, and `g()`.
Post-image: `Traits<acme::Mine>` wrapped in `legacy` (M3), `Mine` and `g()` move
to `acme`, `g()` qualifies `legacy::Traits<Mine>::v`.
