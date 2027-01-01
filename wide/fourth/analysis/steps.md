| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 648 | 1,242 | 31.5 | 2.7 | 64 | 33 | 0.0 | 659 | 32.4 | 34 | 0.98 |
| survey, read | 10.8 | 56 | 1,242 | - | - | - | 647 | 11.0 | 56 | - | 650 | 1.00 |
| survey, placements: discover | 11.8 | 169 | 1,242 | 8.3 | 2.7 | 64 | 958 | 11.9 | 171 | 8.4 | 960 | 0.99 |
| survey, placements: check | 14.6 | 165 | 1,242 | 8.1 | 2.8 | 64 | 1054 | 14.8 | 167 | 8.2 | 1056 | 0.99 |
| survey, placements: rediscover | 17.3 | 27 | 176 | 7.1 | 2.2 | 64 | 1062 | 17.6 | 28 | 7.2 | 1064 | 0.96 |
| survey, with placements | 17.8 | 552 | 1,242 | 26.7 | 2.7 | 64 | 1067 | 18.0 | 562 | 27.2 | 1069 | 0.98 |
| fold 1 | 27.0 | 23 | 1,242 | - | - | - | 1306 | 27.4 | 23 | - | 1302 | 1.00 |
| plan, placements: discover | 27.4 | 234 | 1,242 | 11.6 | 2.9 | 64 | 1306 | 27.8 | 242 | 12.0 | 1302 | 0.97 |
| plan 1 | 31.3 | 649 | 1,242 | 31.9 | 2.9 | 64 | 1319 | 31.8 | 670 | 33.1 | 1319 | 0.97 |
| plan 1, read | 42.1 | 37 | 1,242 | - | - | - | 3053 | 43.0 | 36 | - | 2992 | 1.03 |
| reduce 1 | 42.7 | 37 | 1,242 | - | - | - | 4215 | 43.6 | 37 | - | 4225 | 0.99 |
| plain map | 43.3 | 390 | 1,242 | 17.4 | 3.2 | 63 | 3983 | 44.2 | 400 | 17.9 | 3913 | 0.97 |
| plain map, read 1 | 49.8 | 2 | 1,242 | - | - | - | 4204 | 50.9 | 2 | - | 4174 | 1.10 |
| fold 2 | 49.9 | 23 | 1,242 | - | - | 64 | 4086 | 50.9 | 24 | - | 3961 | 0.97 |
| plan, placements: discover | 50.2 | 235 | 1,242 | 11.6 | 2.8 | 64 | 3968 | 51.3 | 244 | 12.1 | 3652 | 0.96 |
| plan, placements: check | 54.1 | 148 | 1,242 | 7.3 | 2.7 | 64 | 3844 | 55.4 | 150 | 7.4 | 3652 | 0.98 |
| plan 2 | 56.6 | 666 | 1,242 | 32.1 | 3.0 | 64 | 3785 | 57.9 | 685 | 33.2 | 3652 | 0.97 |
| plan 2, read | 67.7 | 37 | 1,242 | - | - | - | 5547 | 69.3 | 36 | - | 5424 | 1.03 |
| reduce 2 | 68.3 | 38 | 1,242 | - | - | - | 6032 | 69.9 | 38 | - | 5901 | 0.99 |
| plain map, read 2 | 69.0 | 4 | 1,242 | - | - | - | 5875 | 70.5 | 4 | - | 5510 | 0.93 |
| definition sets, re-read 1 | 69.0 | 12 | 1 | 11.5 | 1.0 | 1 | 5875 | 70.6 | 17 | 11.3 | 5510 | 0.68 |
| image 1 | 69.2 | 432 | 175,990 | - | - | - | 9616 | 70.9 | 434 | - | 9296 | 1.00 |
| judgment 1 | 76.4 | 729 | 1,242 | 14.0 | 5.4 | 31 | 9617 | 78.1 | 1562 | 22.7 | 9297 | 0.47 |
| judgment 1, read | 88.6 | 45 | 1,242 | - | - | - | 11078 | 104.2 | 44 | - | 10986 | 1.02 |
| compiled comparison 1 | 89.3 | 46 | 0 | - | - | - | 9764 | 104.9 | 34 | - | 13338 | 1.37 |
| list 1 | 90.1 | 41 | - | - | - | - | 9156 | - | - | - | - | - |
| publication | 90.8 | 13 | - | - | - | - | 6778 | - | - | - | - | - |

last line of the log at minute 91.0

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| image | 1 | 432.3 | 432.3 |
| reduce | 2 | 74.4 | 37.7 |
| plan, read | 2 | 74.0 | 37.0 |
| survey, read | 1 | 56.2 | 56.2 |
| compiled comparison | 1 | 46.5 | 46.5 |
| fold | 2 | 46.2 | 23.3 |
| judgment, read | 1 | 44.8 | 44.8 |
| list | 1 | 40.6 | 40.6 |
| publication | 1 | 13.0 | 13.0 |
| plain map, read | 2 | 5.9 | 3.7 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 836 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 64 | 42.1 | 42.1 | 43.0 | 1.4 | 1.5, 1.4, 1.4, 1.3, 1.3 | 0 |
| survey, read | 10.8 | 6 | 0.0 | 0.6 | 3.8 | 0.0 | - | 0 |
| survey, placements: discover | 11.8 | 17 | 14.5 | 15.2 | 16.4 | 0.7 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 16 | 13.7 | 14.6 | 15.9 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.3 | 3 | 10.7 | 11.7 | 12.9 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.8 | 55 | 45.3 | 46.4 | 47.3 | 1.5 | 1.5, 1.5, 1.5, 1.5, 1.4 | 0 |
| fold 1 | 27.0 | 2 | 0.0 | 1.2 | 4.5 | 0.0 | - | 0 |
| plan, placements: discover | 27.4 | 24 | 22.8 | 24.1 | 25.2 | 0.9 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan 1 | 31.3 | 65 | 54.3 | 55.6 | 56.5 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 42.1 | 3 | 0.0 | 2.9 | 6.8 | 0.0 | - | 0 |
| reduce 1 | 42.7 | 4 | 0.0 | 4.1 | 7.5 | 0.0 | - | 0 |
| plain map | 43.3 | 39 | 22.9 | 27.0 | 28.6 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| fold 2 | 49.9 | 3 | 4.8 | 8.7 | 10.2 | 0.1 | - | 0 |
| plan, placements: discover | 50.2 | 24 | 24.6 | 28.6 | 29.8 | 1.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan, placements: check | 54.1 | 15 | 12.2 | 16.1 | 17.6 | 0.5 | 0.5, 0.5, 0.4, 0.4, 0.4 | 0 |
| plan 2 | 56.6 | 66 | 56.6 | 60.4 | 61.3 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 2, read | 67.7 | 4 | 0.0 | 5.4 | 9.8 | 0.0 | - | 0 |
| reduce 2 | 68.3 | 4 | 0.0 | 5.9 | 9.7 | 0.0 | - | 0 |
| definition sets, re-read 1 | 69.0 | 1 | 0.3 | 6.1 | 9.8 | 0.3 | 0.5 | 0 |
| image 1 | 69.2 | 43 | 0.0 | 10.9 | 14.7 | 0.0 | - | 0 |
| judgment 1 | 76.4 | 73 | 11.4 | 20.8 | 24.0 | 2.0 | 2.0, 1.9, 1.6, 1.6, 1.5 | 0 |
| judgment 1, read | 88.6 | 5 | 0.0 | 10.8 | 15.0 | 0.0 | - | 0 |
| compiled comparison 1 | 89.3 | 4 | 0.0 | 11.8 | 16.0 | 0.0 | - | 0 |
| list 1 | 90.1 | 4 | 0.0 | 9.5 | 41.6 | 0.0 | - | 0 |
| publication | 90.8 | 2 | 0.0 | 8.9 | 46.5 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +2212 MiB (8306 -> 10518) at minute 69.4 to 69.6, during: image 1
- +1693 MiB (6613 -> 8306) at minute 69.3 to 69.4, during: image 1
- +1372 MiB (1318 -> 2690) at minute 42.1 to 42.2, during: plan 1, plan 1, read
- +1064 MiB (10083 -> 11147) at minute 71.9 to 72.1, during: image 1
- +1045 MiB (3843 -> 4888) at minute 67.6 to 67.8, during: plan 2, plan 2, read
- +1032 MiB (3177 -> 4209) at minute 43.1 to 43.2, during: reduce 1
- +809 MiB (11250 -> 12059) at minute 89.4 to 89.6, during: compiled comparison 1
- +799 MiB (10278 -> 11077) at minute 89.1 to 89.3, during: judgment 1, read

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 10.8, survey, read: 4276 owned files, --owned paths: 189
- minute 17.3, survey, placements: rediscover: check: 9470 cuts asked, 1242 units, 11761740 answers received, 289571 held, 11472169 not read, 55240668 bytes held, close_observed 0.428 s
- minute 27.0, fold 1: 14494 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 42.1, plan 1, read: 36621510 offers
- minute 49.9, fold 2: 14493 movers, 1 stayers, 0 plan gaps, 1 fixed-point steps
- minute 54.1, plan, placements: check: check: 2 cuts asked, 1242 units, 2484 answers received, 2 held, 2482 not read, 432 bytes held, close_observed 0.000 s
- minute 67.7, plan 2, read: 36621509 offers
- minute 69.0, definition sets, re-read 1: for units that stay: 1 readers affected, 126 sites to look up
- minute 69.2, image 1: 64 units stay in it
- minute 76.4, judgment 1: 2208 files in the image, 14429 movers, 562723 sites
- minute 89.3, compiled comparison 1: list of judgment 1: 7678 items, 33.7 s, OUT/rounds/conflicts.judgment-1.json
- minute 90.8, publication: exit 1: nothing is published: conflicts, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plan, placements: discover | 27.4 | 43 | 15 | 62 to 63 |
| plain map | 43.3 | 850 | 358 | 50 to 63 |
| judgment 1 | 76.4 | 886 | 700 | 18 to 33 |
