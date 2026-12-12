# Group 4b: a relative head next to a token paste

Rule: `--from legacy --to acme`. Policy: `X86::get_A`, `X86::get_B` and `s`
stay; `m` moves.

`#define GET(N) X86::get_##N()` lands `X86::` in `m` (moving) and in `s`
(staying). Both anchors stay, so the head must name `legacy::X86` from both
landings.

Expected (as before WP-405, WP-387 H2): the head written once, rooted, in
the replacement list: `#define GET(N) ::legacy::X86::get_##N()`.

Seen (Kiln at the -161 pin, 8842b9f30): the head `X86` in the replacement
list (m.cpp+118..121) refused `LandingPasted` in
`RequalSession::with_split_segments`, noted
`kiln_landing_pasted@with_split_segments`. (Written `legacy::X86::get_##N()`
in another of Slip's tests, the head refuses the same way in
`with_retained_openings`.) The run pins the movers and ends refusal-free with
`m` staying.

Request: certify a head whose own tokens are plain replacement-list tokens
when only the terminal (`get_##N`) is pasted. The edit replaces `X86` and adds
`::legacy::` before it, and touches no pasted token.

Kiln WP-5137 (K-7, at a3e1ff69e) admits pastes at a member boundary
(`placement_admissible`) and K-6 covers replacement-list names that open a
namespace. Neither is this: here the replacement-list token is a qualifier
of a use, and the paste is the terminal next to it.
