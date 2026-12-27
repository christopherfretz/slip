# WP-794: what is needed to run the mutants again

`$BUILD` and `$NOTES` in the scripts stand for a scratch directory and for the folder the scripts came from: set them to your own.

## mutants/
`mut.py` loads `mutadd.py`; together 24 mutants. `mut.log` is the run on 4dd926fbe8 (22 killed, 2 survived).
1. `python3 mut.py <worktree> check` (no build) names each pattern that no longer matches the tree. All 24 matched on c47f86e2d6. They were not tried on a later head.
2. `TARGET=<target dir> OUT=<log dir> python3 mut.py <worktree> > mut.log`. The first line has to be `none (... ran) passes`, the last one `end`.
   One mutant: its name as second argument. The script reverts all of `crates/` in the worktree, so give it one of its own.
3. `old-answer-stands` needs `forget-test.patch` (also 67f0299ce1); without it 3 survive.

The two survivors, and why they were called equivalent on that head:
- `records-accepts-open`: with `--records-only` an undecided reader is in `unaccepted`, so the image is never accepted and nothing reads the field.
- `needs-second`: a ladder or engine image is accepted only without unaccepted readers, and with `--records-only` all others count as asked,
  so `compared()` is true. The gate without that bookkeeping (`Basis::publication`) is for ordinary runs only.

#496 changes `compare.rs`, `names.rs` and `second.rs`: show both reasons again on the merged head.

## programs/
`progs.py`, `run.py`: the small programs of the package. `twins-gen.py`, `twins-gen2.py`, `whole.py`: generators of right and wrong twins.

## exchanged-friend/
Programs in which an injected friend is found or not found by the order of two readers, with the runner and its results.

## pr-text-old.md
The PR text as last drafted. The live text of the PR counts, not this one.
