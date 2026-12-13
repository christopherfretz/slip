# q6: rooted spelling after `friend` or `constexpr`

Rule: `legacy` to `acme`. Policy: `legacy::Code` and `legacy::Base` stay;
`User` moves.

Inside `User`, `Code` needs qualifying. `Base` has a member named `legacy`,
so the relative `legacy::Code` would find `Base::legacy`. Kiln refuses it
correctly, which leaves only the rooted form. (In the slice, the relative
form gets `NoEvidence` instead: `NsViewError::Unanswerable` or the `requal.rs`
`NoEvidence` producers.)

Expected: `friend ::legacy::Code code_of(...)` (a.h+159) and
`static constexpr ::legacy::Code K{2};` (a.h+249). Both are well-formed.

Seen (`with_split_segments`): `kiln_qualifier_glues` on both. Kiln:
`check_root_boundary`. The token before the added `::` is an identifier,
and `is_root_keyword` lists neither `friend` nor `constexpr`. `public Base`
(a.h+135) gets the same answer for the rooted form; it is certified
relative here.

Slice shape: `friend hash_code ...`, `static constexpr FoldingSetBase::...`,
`: public AllocatorBase<...>`, `public DebugEpochBase`,
`public iterator_facade_base<...>`.

Request: accept a leading `::` after `friend`, `constexpr`, `consteval`,
`constinit`, `mutable`, `virtual`, `explicit`, `public`, `protected`,
`private`, `case`, `co_return`, `co_yield`, `sizeof` and
`alignof` (a keyword that cannot end a nested-name-specifier).
