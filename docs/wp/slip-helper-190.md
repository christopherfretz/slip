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
Kiln WP-5219 tracks two ways to recover the exact lookup.
The first resolves segment reopenings by semantic namespace, with ambiguous
inline targets refused. The second answers at a site that precedes a
disjoint refusing opening. Both have Clang-clean inputs and an explicit
inline control in the recorded probe.
[Kiln repro and results](https://github.com/christopherfretz/slip/tree/3fa1fc71e2e639d91420557a0b815912ad141a19/evidence/190-kiln-partial-projection)

The first review round's unforced slice at `ce69214f1` matched main with
938 of 2,842 movers, 133 reliable verdicts, zero verify rejections and zero
wrong verdicts. The F5 run at `e404a0064` kept 2,828 movers and reduced
Clang rejections from 121 to 107. The remaining reports were attributed to
four forced ranges.
[First-round F5 evidence](https://github.com/christopherfretz/slip/tree/probes/190-m1-f5-measure)

## Review round 2 measurements

The unforced lib-support-slice at `d4145e6a25dd49407e81554421c6b8b7df4236e2`
moved 938 of 2,842 entities (33.0%), matching main. It had 12 verified,
121 verified by outcome, six indeterminate, and zero wrong verdicts. It
adopted 567 pins, compared with 565 on main.

The forced F5 run at `df81eae92d99d2520f0e1c508ab6d2cfac030bff` moved
2,828 of 2,842 entities (99.5%). All 107 Clang rejections were attributed
to exactly four forced ranges. The run had zero old-leg rejections,
33 indeterminate, and zero wrong verdicts.

## Follow-ups

- A plain retarget can move a directive even when a later read-only header
  reopens the old root with an empty namespace. Clang accepts the image.
  Verify reports a removed old directive.
- A macro-spelled directive shared by two observers takes the per-use
  fallback and keeps the original directive. Both observers compile.
  Verify still reports the old directive as removed in both observers.

Both cases reproduce on main. Verify rejects both, and neither appeared in
the measured slice.
[Review reproductions](https://github.com/christopherfretz/slip/blob/cb301ac7cb5e6fffe5ef608e1d5eb1fa31864f1a/crates/slip_cli/tests/migrate_run/zz_review_190_r2.rs)
