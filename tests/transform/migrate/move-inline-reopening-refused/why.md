09 §5.3 `inline_reopening`: an owned block reopens `v1` without `inline` while
the first opening of `legacy::v1` is in a read-only file (`dep/inline_ns.h`).
Moving the block into `acme` would make `acme::v1` non-inline, breaking lookup
of `acme::mover()`.
Expected refusal: `refuse(inline_reopening)` at `a.cpp:3:1` pinning
`legacy::v1::mover()`.

WP-194 fix round 5 (ruling 1): whether an extension of an inline namespace
writes `inline` comes from Kiln's records alone (`slip_kiln::openings::
written_inline`), which do not say it yet (Kiln WP-3850). The opening is
`Unknown`, so the refusal is `inline_mismatch` with the note `cause
kiln/written-inline`, pinning the same mover; it becomes `inline_reopening`
again once Kiln records the keyword.
