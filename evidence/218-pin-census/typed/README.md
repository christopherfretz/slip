# Rule M control typed lookup census

The raw replay is on `probes/218-replay-out` at `e1b8c0b2e`. Its
`evidence/218-pin-census/out` directory contains the checked ledger and
coverage table. Extract `rounds-trace-judge.tar.xz` into that directory.
The historical OFF table uses the Rule M control's typed answers for the
ranges shared by the two runs. It retains the original OFF key membership
and adoption classes.

The archive replaces the corpus prefix with the literal `$CORPUS`. Match
that same prefix in each roster before joining.

```sh
sed 's@/build/slip-helper/corpus@\$CORPUS@g' \
  evidence/218-pin-census/rosters/206c/key-sites.tsv > control-roster.tsv
python3 -B evidence/218-pin-census/aggregate.py control-roster.tsv RAW_REPLAY OUT \
  --require-covered-keys --require-complete-coverage
```

The historical join uses the same command with the `208a-off` roster. The
published per-key and shape tables are exact membership joins. A typed
signature spanning several answers records the observed union at known
or feasible adopting ranges. See `docs/design/pin-census-lookup.md` for
the seven keys whose feasible ranges do not yield a single answer.
