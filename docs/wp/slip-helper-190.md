# Directive pairing when the old namespace moves

PR [#248](https://github.com/christopherfretz/slip/pull/248) fixes the
14 M1 F5 translation units that failed to parse when a paired using-directive
still named a namespace whose declarations had all moved.

An editable using-directive keeps both legs when Kiln's projected lookup
finds the original namespace at its written site. A new-only nomination
requires absence of the written and canonical old paths, a Kiln whole-rename
certificate covering every opening, and a matching projected lookup for the
new spelling. The whole-rename requirement includes later openings, whose
members could still be found through the old directive. An inconclusive
answer from an available projection requests pins. Multiple observers of a
physical nomination must agree on an edit. When a shared pair cannot be
written, only a tier-0 nomination can veto a different reader's retarget
over that physical text. Macro-spelled nominations keep the per-use fallback.

The ordinary pair applies when Kiln cannot build the full projection.
Kiln WP-5219 (kiln-1702) tracks two ways to recover the exact lookup.
The first resolves segment reopenings by semantic namespace, with ambiguous
inline targets refused. The second answers at a site that precedes a
disjoint refusing opening. Both have Clang-clean inputs and an explicit
inline control in the recorded probe.
[Kiln repro and results](https://github.com/christopherfretz/slip/tree/3fa1fc71e2e639d91420557a0b815912ad141a19/evidence/190-kiln-partial-projection)

The first review round's unforced slice at `ce69214f1` matched main with
938 of 2,842 movers, 133 reliable verdicts, zero verify rejections and zero
wrong verdicts. The F5 run at `e404a0064` kept 2,828 movers and reduced
Clang rejections from 121 to 107. The remaining reports were attributed to
four forced ranges. The review round 2 product and F5 comparisons use
separate freezes.
[First-round F5 evidence](https://github.com/christopherfretz/slip/tree/probes/190-m1-f5-measure)
