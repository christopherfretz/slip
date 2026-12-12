# Group 7: the written shape of a name in an inline namespace that the projection creates

Rule: `--from legacy --to acme`. Policy: `only legacy::sys::*`.

    namespace legacy { namespace sys { inline namespace v2 { constexpr int fresh(); } } }
    static_assert(legacy::sys::fresh() == 5);

Expected: `acme::sys::fresh()`, without the inline namespace, as it was
written. Writing `v2` pins the use to that inline version, which defeats
inline-namespace versioning.

Seen (Kiln at 8842b9f30, `RequalSession::with_split_segments`):
`respell_admissible_projected` certifies `acme::sys::v2` (2 components, both
unrooted and rooted). Slip writes `acme::sys::v2::fresh()`.

Slip asks for the shorter written shape first through `respell_admissible`, with
the namespace that holds the projected owner's inline namespaces as the target.
That works when the projected owner is a namespace of the unit: in the
`wp398_inline_view` render test, `::legacy::f(r, s)` is certified instead of
`::legacy::v1::f(r, s)`. Here the projected owner is `NsRef::New` (`acme::sys::v2`
exists only in the projection). The session builds its own
`NsCounterfactual`, so Slip cannot learn whether that namespace is inline or
what its parent is, and it has no target to propose.

Not refused by Kiln: Slip has no way to ask the question.

Request (any one of these):

- a session query for a projected namespace's parent and inline flag (for
  example, the `NewNs` of an `NsRef::New`);
- a `respell_admissible_projected` variant that leaves out the inline
  namespaces the written name passed over;
- the projected owner's path with an inline flag per component.

Slip then proposes the elided form and Kiln certifies it.
