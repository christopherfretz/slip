# WP-537 nested directive and isolation probe

Run `python3 evidence/nested-directive-queue/run.py path/to/slip new-output-directory`.
Use a fresh output directory for each case. Each line lists the step, isolation stage, trial element IDs and number of rejection rows. The output directory retains the original sources, all checkpoints, the patch and summary.

- The default case has a rebuilt header that keeps `old::N::x`, an editable header moving `old::N::y` and three types, and 117 type references in a rebuilt include. The pair makes `N::x` ambiguous. At `d2da211b3`, rows go 117 → 2 → 117 → 0. Three imports are accepted and no pin is needed.
- `--member` uses just `N::x` and `N::y`. The latter needs the moved member. Compact namespace syntax requires a pin on this head. Adding `--braces` writes the opening as two blocks. The same use gets a named import in the original nested namespace and both declarations keep their intended sides.
- `--queue` adds three independently requested aliases in the rebuilt include and two further generated readers. The latter need imports which break two other readers' static assertions through overload selection. The first trial has six elements. The comparison at step 3 removes the bundle. The directive is tested alone at 7. The final result publishes with six aliases and two pins in 16 steps, 13 worker comparisons. `--queue --reverse` reverses the compilation database and gives the same trace.
