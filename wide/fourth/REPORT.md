all of clang, eighteen names renamed, 1,242 units (0 left out), 64 CPUs, tool 82e4426afef8 (front end 80acbb934e4c), one judgment: judgment y at minute 89.3 (began 76.4); ended by itself y (exit 1, stop conflicts); list y: 7,678 items, 1,357 roots, conflicts 2, gaps 7,676 (spelling 7,264, proof 412); readers accepted 165, refused 23, image not parsed 1,054, without a verdict 0; stayers 1 of 14,494; plan rounds before the judgment 2; judgment workers 33 (peak of one worker 2.0 GiB); top process peak 12.7 GiB (the tool's figure); all processes peak 60.4 GiB (sampled)

First version: the counts alone. The causes, the roots and the tables follow. Every figure is from one run.

## Beside the third pass's first judgment

| | Third pass | This pass |
|---|---|---|
| readers accepted | 69 | 165 |
| readers refused | 64 | 23 |
| images not parsed | 1,109 | 1,054 |
| stayers | 3 | 1 |
| minute the judgment began | 78.1 | 76.4 |
| minute it was read | 104.9 | 89.3 |
| workers in the judgment, most | 9 | 33 (31 by the samples) |
| top process peak, GiB | 19.6 | 12.7 |
| all processes peak, GiB | 81.4 | 60.4 |

The third pass's peaks are those of its whole run, which went on after its first judgment; this run ended after one.

## The four cures, by the counts

- **W1, in part.** No image has its first error in `StmtNodes.inc` (then 576), and 557 items are `place_read_two_ways`. But 137 images have their first error in `Analyses.def`, where a macro argument did get a qualified name (`::llvm::PurgeStmt`).
- **W2, in part.** First error `expected namespace name`: 522 images (then 248); `use of undeclared identifier 'clang'`: 93 (then 65); and 222 more have `no member named 'clang' in the global namespace`. In the image 346 of 1,272 using-directives that name `clang` are retargeted and 926 are not.
- **W3, yes.** One worker's peak is at most 2.0 GiB (then 6.2), up to 33 ran at once, and the judgment took 12.1 minutes (then 26.0).
- **W4, yes.** `conflicts.judgment-1.json` and `.txt` exist; items, roots and every item id agree with the final list.
