# Scripts of WP-859

Most are those of WP-850 (`probes/wp850/scripts/`), `holds.py` is that of WP-835. `RECIPE_DIR` and `RECIPE_WORK` are the recipe's; `STANDIN` is `$RECIPE_WORK/standin`, OUT the directory of a run, RESULT the directory above this one.

- `before.sh`, `select.py`: the unmoved `BasicTests`, the 104 units and the 318 owned files, the tool's identity.
- `run.sh NAME`: the run, both trial switches on. Beside it `watch.py OUT` (memory once a minute; keeps the verify shards of judgments that the tool deletes) and `keep_maps.py OUT` (the same for the map shards of the plans).
- `progress.sh NAME RESULT`: the recipe's counter, `progress.md`.
- `mains.py OUT`: observer to file. `shards.py SLIP OUT`: the verify shards as JSON lines, in `OUT/dump`; of a shard written twice the last one counts.
- `tables.py OUT RESULT J...`: `judgments.tsv`, `not-parsed.tsv`, and `rejected-rows.tsv` for the judgments J.
- `holds.py SUMMARY OUT.tsv`: `holds-by-cause.tsv`. `results.py OUT RESULT ROWS`: `holds-by-plan.tsv`, and the largest groups of rejected rows beside those of WP-850.
- `lookups.py SLIP OUT J N`: what differs at the N largest places of judgment J. `moved.py`: `moved.tsv`.
- `cut.py OUT RESULT`: the log, the cut summary and the patch without local paths.
- `proof-prepare.sh`, `proof.sh PATCH`: the copy of the tree, the rebuild, `BasicTests`.
- `image.py OUT TO`: the images of the judgments as files, from the store, and the count of their using-directives. The images are sources and are not in this branch.
- `pairs.py SLIP OUT PLAN RESULT`: `pairs-plan-PLAN.tsv`, the paired directives of a plan and the movers they are written for.
- Not used here, since nothing was published: `moved.py`, `proof-prepare.sh`, `proof.sh`.
