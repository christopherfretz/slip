# The scripts behind `../a/`

`$STANDIN` is the folder with `root/` (the tree), `work/` (the database, `closure-meta.json`, the policy), `bin/slip` (the tool) and `out/`. `OUT` is `$STANDIN/out/<name>`, one run's output; `RESULT` is the folder for the results. Before the first call: `source env.sh` of the recipe, then `export STANDIN=$RECIPE_WORK/standin RECIPE_DIR`. `SLIP` names another tool than `$STANDIN/bin/slip`.

During the run (both in the background, started together):

- `run.sh <name> [more options of the tool]`: the run itself; writes `OUT` and at the end `OUT/rc`.
- `watch.py OUT`: a memory sample a minute, and a hard link of each judgment's shards in `OUT/snap`. **It has to run beside the tool**: the tool deletes the shards of older judgments, and `shards.py` reads them from there. Start it as soon as `OUT` exists; it ends with the run.

After it, or at any time while it runs, in this order:

1. `shards.py $STANDIN/bin/slip OUT/snap OUT/dump`: the shards as JSON lines (each judgment once).
2. `mains.py OUT`: which reader is which source file.
3. `export.py OUT RESULT`: `judgments.tsv` and `judgments/J<n>.tsv`.
4. `mkdir -p RESULT/first-losses; export.py OUT RESULT --losses <n>`: `first-losses/` for judgment n; take the one with the most accepted readers in column 3 of `judgments.tsv`, the latest of equals. Empty the folder before another n.
5. `holds.py OUT/summary.json RESULT/holds-by-cause.tsv`: the holds by cause and by reason (the finished run only).
6. `cut.py OUT RESULT`: `holds-entities.tsv`, `summary-cut.json`, `final.patch`, `migrate.log`, `memory.tsv`, all with local paths removed; prints the memory peaks (the finished run only).

The proof of the patch:

- `proof-prepare.sh`: a real copy of the tree in `$STANDIN/proof` (can be made before the run ends).
- `proof.sh RESULT/final.patch`: applies it there, compiles the 104 units again, links and runs `BasicTests`. It leaves the generator tools out, see `../a/figures.md`.

`common.py` holds the path removal; it has no command. By hand, with no script: `figures.md` (from the log's last lines, `/usr/bin/time -v`, and the peaks that `cut.py` prints) and `top-causes.md` (read from `holds-by-cause.tsv`, `holds-entities.tsv` and the rows in `judgments/`).

Checked on run A: steps 1 to 6 give the files in `../a/` again, byte for byte.
