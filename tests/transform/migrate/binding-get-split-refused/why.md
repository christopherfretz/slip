09 §6.2 R6c: a structured binding looks up non-member `get<I>` by ADL only;
moving `legacy::Pair` to `acme` while read-only `legacy::get` stays in `legacy`
loses `get`, so R6c refuses `implicit_split` at the binding declaration.
Pre-image: minimal self-contained `std::tuple_size`/`tuple_element` and read-only
`legacy::get<I>` template; owned `legacy::Pair`; global `auto [a, b] = p;`.
Expected refusal: `refuse(implicit_split)` at `a.cpp:20:3` pinning `legacy::Pair`.
Wrong edit: moving `Pair` to `acme` fails to compile (`no matching 'get'`).
