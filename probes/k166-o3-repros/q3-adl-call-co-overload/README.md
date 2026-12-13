# q3: call with ADL arguments, sibling overload in the callee's namespace

Rule: `legacy` to `acme`. Policy: `legacy::en::read` stays (both
templates); `order` and `read16` move.

`read16` calls `read<int>(p, o)` unqualified (a.h+302). Expected:
`legacy::en::read<int>(p, o)` in some form. The other `read` template is
in the same namespace and the unqualified call's ordinary lookup found it
too, so the qualified set has no new candidate.

Seen (`with_split_segments`): `kiln_qualifier_unstable`. Kiln:
`check_qualified_candidates` (`requal/adl_call.rs`). Every non-selected
entry of the qualified set must be a function declared in an associated
namespace of the call; `legacy::en` is not one (the argument's namespace is
where `order` lands), so the sibling `read` is refused as an extra
candidate.

Slice shape: `read<uint16_t>(P, E)` in Endian.h (`read16`, `read32`, ...),
where `endianness` is in `llvm` and `read` in `llvm::support::endian`.

Request: accept non-selected entries the unqualified call's ordinary lookup
also found.
