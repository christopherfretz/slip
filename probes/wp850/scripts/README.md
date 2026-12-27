# Scripts of WP-850

`RECIPE_DIR` and `RECIPE_WORK` are the recipe's, `STANDIN` is `$RECIPE_WORK/standin`. OUT is the directory of a run, RESULT this directory.

- `aliases.py`: step 0.
- `run.sh`: the run. `watch.py`: beside it, keeps the shards of judgments that the tool deletes. `mains.py`: observer to file.
- `progress.sh NAME RESULT`: the recipe's counter, `progress.md`.
- `shards.py SLIP OUT`: the verify shards as JSON lines, in `OUT/dump`; of a shard written twice the last one counts. `tables.py OUT RESULT J...`: `judgments.tsv`, `not-parsed.tsv`, `rejected-rows.tsv` for the judgments J.
- `results.py OUT RESULT ROWS`: `holds-by-cause.tsv`, and the largest groups beside the reference's. `moved.py`: `moved.tsv`.
- `lookups.py SLIP OUT J N`: what differs at the N largest places of judgment J, `lookups-judgment-*.tsv`; `TOOLS` is this directory.
- `cut.py OUT RESULT`: the log, the cut summary and the patch without local paths.
- `proof-prepare.sh`, `proof.sh PATCH`: the copy of the tree, the rebuild, `BasicTests`.
