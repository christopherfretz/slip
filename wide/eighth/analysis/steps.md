| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 645 | 1,242 | 31.9 | 2.9 | 64 | 34 | - | - | - | - | - |
| survey, read | 10.8 | 56 | 1,242 | - | - | - | 647 | - | - | - | - | - |
| survey, placements: discover | 11.7 | 172 | 1,242 | 8.5 | 2.8 | 64 | 958 | - | - | - | - | - |
| survey, placements: check | 14.6 | 176 | 1,242 | 8.7 | 2.7 | 64 | 1054 | - | - | - | - | - |
| survey, placements: rediscover | 17.5 | 27 | 176 | 7.1 | 2.2 | 64 | 1062 | - | - | - | - | - |
| survey, with placements | 17.9 | 556 | 1,242 | 26.9 | 3.0 | 64 | 1066 | - | - | - | - | - |
| fold 1 | 27.2 | 24 | 1,242 | - | - | - | 1307 | - | - | - | - | - |
| plan, placements: discover | 27.6 | 228 | 1,242 | 11.3 | 2.7 | 64 | 1307 | - | - | - | - | - |
| plan 1 | 31.4 | 646 | 1,242 | 31.7 | 2.8 | 64 | 1329 | - | - | - | - | - |
| plan 1, read | 42.2 | 36 | 1,242 | - | - | - | 2744 | - | - | - | - | - |
| reduce 1 | 42.8 | 35 | 1,242 | - | - | - | 3946 | - | - | - | - | - |
| plain map | 43.4 | 393 | 1,242 | 19.5 | 3.4 | 64 | 3759 | - | - | - | - | - |
| plain map, read 1 | 49.9 | 2 | 1,242 | - | - | - | 3934 | - | - | - | - | - |
| image 1 | 49.9 | 30 | 6,036 | - | - | - | 6991 | - | - | - | - | - |
| judgment 1 | 50.4 | 2716 | 1,242 | 85.9 | 4.2 | 46 | 6992 | - | - | - | - | - |
| judgment 1, read | 95.7 | 154 | 1,242 | - | - | - | 8621 | - | - | - | - | - |
| compiled comparison 1 | 98.3 | 58 | 0 | - | - | - | 7497 | - | - | - | - | - |
| list 1 | 99.2 | 49 | - | - | - | - | 6730 | - | - | - | - | - |
| publication | 100.0 | 16 | - | - | - | - | 6416 | - | - | - | - | - |

last line of the log at minute 100.3

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| judgment, read | 1 | 154.3 | 154.3 |
| compiled comparison | 1 | 58.2 | 58.2 |
| survey, read | 1 | 56.0 | 56.0 |
| list | 1 | 48.6 | 48.6 |
| plan, read | 1 | 35.6 | 35.6 |
| reduce | 1 | 34.8 | 34.8 |
| image | 1 | 30.3 | 30.3 |
| fold | 1 | 23.5 | 23.5 |
| publication | 1 | 15.9 | 15.9 |
| plain map, read | 1 | 2.4 | 2.4 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 461 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 65 | 44.1 | 44.2 | 43.7 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 10.8 | 6 | 0.0 | 0.6 | 3.4 | 0.0 | - | 0 |
| survey, placements: discover | 11.7 | 17 | 15.3 | 16.0 | 16.8 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 17 | 13.2 | 14.2 | 15.0 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.5 | 3 | 10.8 | 11.8 | 12.6 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.9 | 56 | 45.4 | 46.4 | 47.0 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.2 | 3 | 0.0 | 1.3 | 4.2 | 0.0 | - | 0 |
| plan, placements: discover | 27.6 | 23 | 23.1 | 24.4 | 25.2 | 0.9 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 31.4 | 64 | 48.9 | 50.2 | 50.7 | 1.7 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 42.2 | 4 | 0.0 | 2.7 | 6.1 | 0.0 | - | 0 |
| reduce 1 | 42.8 | 3 | 0.0 | 3.5 | 6.5 | 0.0 | - | 0 |
| plain map | 43.4 | 40 | 28.6 | 32.4 | 33.3 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| image 1 | 49.9 | 3 | 0.0 | 9.5 | 12.6 | 0.0 | - | 0 |
| judgment 1 | 50.4 | 271 | 49.1 | 55.9 | 67.0 | 3.3 | 3.3, 3.3, 3.2, 3.2, 3.0 | 0 |
| judgment 1, read | 95.7 | 16 | 0.0 | 8.4 | 22.0 | 0.0 | - | 0 |
| compiled comparison 1 | 98.3 | 5 | 0.0 | 9.6 | 23.2 | 0.0 | - | 0 |
| list 1 | 99.2 | 5 | 0.0 | 7.4 | 21.0 | 0.0 | - | 0 |
| publication | 100.0 | 2 | 0.0 | 6.6 | 20.2 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +2748 MiB (7025 -> 9773) at minute 50.2 to 50.4, during: image 1
- +2082 MiB (4943 -> 7025) at minute 50.1 to 50.2, during: image 1
- +986 MiB (8620 -> 9606) at minute 98.3 to 98.4, during: judgment 1, read, compiled comparison 1
- +974 MiB (1328 -> 2302) at minute 42.1 to 42.2, during: plan 1, plan 1, read
- +910 MiB (4033 -> 4943) at minute 49.9 to 50.1, during: plain map, plain map, read 1, image 1
- +751 MiB (2814 -> 3565) at minute 43.1 to 43.2, during: reduce 1
- +385 MiB (3565 -> 3950) at minute 43.2 to 43.4, during: reduce 1, plain map
- +314 MiB (648 -> 962) at minute 14.5 to 14.7, during: survey, placements: discover, survey, placements: check

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 10.8, survey, read: 4276 owned files, --owned paths: 189
- minute 17.5, survey, placements: rediscover: check: 9408 cuts asked, 1242 units, 11684736 answers received, 289509 held, 11395227 not read, 55228296 bytes held, close_observed 0.429 s
- minute 27.2, fold 1: 14429 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 42.2, plan 1, read: 36604447 offers
- minute 49.9, image 1: 0 units stay in it
- minute 50.4, judgment 1: 2200 files in the image, 14429 movers, 654029 sites
- minute 98.3, compiled comparison 1: list of judgment 1: 1641 items, 44.1 s, OUT/rounds/conflicts.judgment-1.json
- minute 100.0, publication: exit 1: nothing is published: conflicts, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plain map | 43.4 | 19 | 19 | 62 to 63 |
| judgment 1 | 50.4 | 876 | 2571 | 34 to 47 |
