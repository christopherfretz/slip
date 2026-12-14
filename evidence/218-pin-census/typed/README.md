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
  evidence/218-pin-census/typed/206c/active-key-sites.tsv > control-roster.tsv
python3 -B evidence/218-pin-census/aggregate.py control-roster.tsv RAW_REPLAY OUT \
  --require-covered-keys --require-complete-coverage
```

The historical join uses the same command with the `208a-off` roster.
The per-key and shape tables are exact membership joins. The historical
roster does not have corresponding historical D-1 sidecars, so the
typed signature remains the observed union for seven keys whose feasible
ranges differ.

For the control, derive `without-offer.tsv` from the checked D-1 sidecars.
Every row has an original refusing reader that cannot join a judge
candidate, so its range cannot defer.

```sh
python3 -B evidence/218-pin-census/nondeferable.py \
  evidence/218-pin-census/rosters/206c/key-sites.tsv RAW_REPLAY without-offer.tsv
python3 -B evidence/218-pin-census/resolve-ledger.py \
  KEPT_CONTROL GEOMETRY RESOLVED --nondeferable without-offer.tsv
```

The resolved key-site table must match `206c/active-key-sites.tsv`. All
control rows are active. A control signature with multiple classes comes
from different adopting ranges or different readers of one range.
