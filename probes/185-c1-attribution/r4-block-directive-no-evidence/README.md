# r4: a block-scope using-directive makes every spelling in its block `NoEvidence`

Rule `legacy acme`, policy `stay legacy::sys::keep(long)`.

`keep` stays in `legacy::sys`. `Point` moves to `acme::sys`. Inside `keep`'s body,
`using namespace other;` nominates an unrelated namespace (not under `--from`). The use
of the mover `Point` in that block needs a respelling.

Seen (Slip 1aeb73910, Kiln d57459ef4): `Point` (h.h+210..215) is refused
`kiln_no_evidence@with_split_segments`: written, relative and rooted forms all refuse.
Drop the block directive and the same use is certified (checked with a variant that
qualifies `other::` instead). This is a Kiln request: the block directive nominates
nothing the projection changes.

Expected: `acme::Point`, or `::acme::sys::Point`, certified.

Lib/Support: `include/llvm/Support/Chrono.h` `toUtcTime`
(`using namespace std::chrono; return UtcTime<seconds>(seconds(T));`). This is the round-8
`kiln_no_evidence` site, and the root of the `UtcTime` / `operator<<` stayers.
