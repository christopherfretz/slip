# q1: split redeclaration behind a refused wrap (not a Kiln request)

Rule: `legacy` to `acme`. Policy: `legacy::keep1` and `legacy::keep2` stay;
`Sem`, `use` and `other` move.

`fwd.h` declares `struct Sem;` in the same opening as the stayers, and
`keep2` sits in an `#if`/`#else` chain. Slip's wrap of that opening is
refused: the stayer run ends inside the chain, before its `#endif`
(`stay_not_honoured: cond_imbalance`, `fwd.h+13..22`). The opening stays
retained, so `struct Sem;` stays in `legacy` while its definition in
`a.cpp` moves.

Seen (`with_retained_openings`): `kiln_qualifier_unstable` on `Sem`
(a.cpp+43, +84) and `legacy::Sem` (a.cpp+142). Kiln:
`NsViewError::SplitRedeclaration` from `projected_entity_owner`
(ordinary redeclarations project to different scopes), mapped by
`lookup_refusal`.

Kiln's answer is right for that input. The cause is the refused wrap. In
the slice, the openings holding `struct fltSemantics;` (APFloat.h) and the
opaque `enum OpenFlags/CreationDisposition/FileAccess : unsigned;`
(raw_ostream.h) are refused the same way, and every probed
`stay_not_honoured` note says `cond_imbalance`. With the chain wholly inside
the run (`#if 1 ... #endif`), the wrap is written and no site refuses.
