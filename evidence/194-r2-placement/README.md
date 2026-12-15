# Placement changes in WP-449 round 2

These source witnesses use Kiln integration commit
`6a230d5255de7a0e02cbf0f9aee89620eb9d6a60`; see the manifest next to
this file. Use the Slip toolchain setup, check out that Kiln commit, and
run `bash evidence/194-r2-placement/run.sh` from this checkout. Each
record gives a C++17 compile view, a byte cut, the normal placement
answer and the first unwaived hazard. The two modes are strict and
single-command A6. A positive single-command A6 answer still requires
database-wide closure for its exact arm before Slip may use it.

## W1 identity macro

`w1-identity` queries byte 19 before `int s()` and byte 40 before the
first conditional, under `-DB`. Both cuts refuse with
`ConditionalArmChangesScope` (WP-5217 R1, unread `#ifdef A` at
`[121,129)`). The arm appears after the close of the namespace and
only defines `namespace` as the same token. Changing only the macro's
name to `UNUSED`, or removing the last conditional, certifies both
cuts in strict mode. A6 certifies the original case with an exact
receipt, but `-DA` observes that arm in the actual two-command test.

Expected strict answer: certify. The edit site precedes the macro's
definition even when it is active. In a subsequent use, an
object-like self-reference leaves the original keyword after rescan.
Keep the original asymmetric fixture for the reducer while Kiln
evaluates the strict placement answer.

## Conditional member runs

- **b1 (WP-5217 R1).** Each view sees a different replacement for
  `MAYBE`. The strict checks at bytes 191 and 237 refuse and the
  macro-written opening falls back to `macro_body`. The exact arm
  that local A6 would waive is read by the other command.
- **k1c (WP-5217 R1).** `TWO` expands to two declarations in one view
  and one in the other. Byte 200 after the invocation refuses in both
  strict views. The reducer holds `m`, `m2` and `n` together.
- **p24b (WP-5217 R1).** The two views disagree on whether `MAYBE`
  contributes a declaration. Strict placement refuses at bytes 178
  and 208. The run refuses with `stay_not_honoured` and pins `m0`
  and `m`. Local A6 cannot provide a database-wide waiver for what
  both compile views jointly read.
- **q2d (WP-5217 R2).** `CAT(name, space)` makes the actual scope
  keyword in a live macro. Cuts at 88, 117 and 157 give `UnknownText`
  in strict and A6 modes. The planner refuses both macro-written
  openings. Neither option supplies a proof of the live paste.
