09 §4 S4 (a), §5.1 M4, §6.2 R6c, R4: `get` is in S4's default `adl-hook` list,
so owned `legacy::get<I>(const DepPair &)` stays in `legacy` with read-only
`legacy::DepPair`, and R6c keeps the structured binding `auto [a, b] = p;` when
`sum()` moves to `acme`.
Pre-image: read-only `legacy::DepPair` with `std::tuple_size`/`tuple_element`;
owned `legacy::get<I>` and `legacy::sum()`.
Post-image: `get` stays in `legacy` (S4+M4); `sum()` moves to `acme` with
`legacy::DepPair` (R4) and binding kept (R6c).
Wrong edit: moving `get` to `acme` fails to compile (`no matching 'get'`).
