| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 664 | 1,236 | 33.0 | 2.8 | 64 | 33 | 0.0 | 665 | 33.4 | 29 | 1.00 |
| survey, read | 11.1 | 32 | 1,236 | - | - | - | 543 | 11.1 | 32 | - | 540 | 1.01 |
| survey, placements: discover | 11.6 | 176 | 1,236 | 8.7 | 2.7 | 64 | 853 | 11.7 | 176 | 8.8 | 843 | 1.00 |
| survey, placements: check | 14.6 | 172 | 1,236 | 8.5 | 2.7 | 64 | 949 | 14.6 | 170 | 8.5 | 938 | 1.01 |
| survey, placements: rediscover | 17.4 | 28 | 176 | 7.5 | 2.2 | 64 | 957 | 17.4 | 28 | 7.4 | 946 | 1.02 |
| survey, with placements | 17.9 | 576 | 1,236 | 28.1 | 2.9 | 64 | 962 | 17.9 | 571 | 28.0 | 951 | 1.01 |
| fold 1 | 27.5 | 23 | 1,236 | - | - | - | 1197 | 27.4 | 23 | - | 1180 | 1.01 |
| plan, placements: discover | 27.9 | 261 | 1,236 | 12.8 | 2.5 | 64 | 1603 | 27.8 | 283 | 14.0 | 1534 | 0.92 |
| plan, placements: check | 32.2 | 170 | 1,236 | 8.5 | 2.7 | 64 | 1789 | 32.5 | 168 | 8.4 | 1705 | 1.01 |
| plan, placements: rediscover | 35.1 | 58 | 286 | 11.1 | 2.6 | 64 | 1818 | 35.3 | 66 | 11.9 | 1734 | 0.88 |
| plan 1 | 36.0 | 716 | 1,236 | 34.6 | 2.8 | 64 | 1818 | 36.4 | 720 | 35.0 | 1735 | 0.99 |
| plan 1, read | 48.0 | 238 | 1,236 | - | - | - | 2603 | 48.4 | 252 | - | 3015 | 0.94 |
| reduce 1 | 51.9 | 208 | 1,236 | - | - | 40 | 3295 | 52.6 | 210 | - | 3747 | 0.99 |
| plain map | 55.4 | 437 | 1,236 | 15.6 | 3.2 | 53 | 3295 | 56.1 | 436 | 15.2 | 3747 | 1.00 |
| plain map, read 1 | 62.7 | 54 | 1,236 | - | - | - | 3335 | 63.4 | 62 | - | 3747 | 0.88 |
| fold 2 | 63.6 | 24 | 1,236 | - | - | - | 3252 | 64.4 | 25 | - | 3681 | 0.96 |
| plan, placements: discover | 64.0 | 270 | 1,236 | 13.4 | 2.7 | 64 | 3252 | 64.8 | 282 | 13.9 | 3681 | 0.96 |
| plan, placements: check | 68.5 | 166 | 1,236 | 8.2 | 2.5 | 64 | 3252 | 69.5 | 166 | 8.3 | 3681 | 1.00 |
| plan, placements: rediscover | 71.3 | 66 | 290 | 11.5 | 2.4 | 64 | 3252 | 72.3 | 69 | 11.5 | 3681 | 0.95 |
| plan 2 | 72.4 | 718 | 1,236 | 34.5 | 2.8 | 64 | 3252 | 73.5 | 717 | 34.6 | 3681 | 1.00 |
| plan 2, read | 84.3 | 245 | 1,236 | - | - | - | 3252 | 85.4 | 250 | - | 3681 | 0.98 |
| reduce 2 | 88.4 | 212 | 1,236 | - | - | - | 3421 | 89.6 | 205 | - | 3877 | 1.03 |
| plain map, read 2 | 92.0 | 54 | 1,236 | - | - | - | 3460 | 93.0 | 57 | - | 3877 | 0.96 |
| definition sets, re-read 1 | 92.9 | 17 | 12 | 11.3 | 1.5 | 12 | 3461 | 124.5 | 255 | 11.5 | 3898 | 0.07 |
| image 1 | 93.2 | 443 | 235,190 | - | - | - | 6372 | 128.8 | 10 | - | 5487 | 44.28 |
| judgment 1 | 100.5 | 1378 | 1,236 | 18.6 | 4.7 | 33 | 6372 | - | - | - | - | - |
| judgment 1, read | 123.5 | 35 | 1,236 | - | - | - | 7978 | - | - | - | - | - |
| compiled comparison 1 | 124.1 | 37 | 0 | - | - | - | 13093 | - | - | - | - | - |
| list 1 | 124.7 | 98 | - | - | - | - | 13105 | - | - | - | - | - |
| publication | 126.3 | 41 | - | - | - | - | 12519 | 128.9 | 7 | - | 5487 | 5.80 |

last line of the log at minute 127.0

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| plan, read | 2 | 482.9 | 245.3 |
| image | 1 | 442.8 | 442.8 |
| reduce | 2 | 420.0 | 211.8 |
| plain map, read | 2 | 108.8 | 54.5 |
| list | 1 | 97.7 | 97.7 |
| fold | 2 | 47.3 | 24.1 |
| publication | 1 | 40.6 | 40.6 |
| compiled comparison | 1 | 37.4 | 37.4 |
| judgment, read | 1 | 34.7 | 34.7 |
| survey, read | 1 | 32.3 | 32.3 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 1746 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 66 | 43.6 | 43.6 | 42.9 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 11.1 | 3 | 0.0 | 0.5 | 3.0 | 0.0 | - | 0 |
| survey, placements: discover | 11.6 | 18 | 16.1 | 16.6 | 17.2 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 17 | 14.0 | 14.8 | 15.5 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.4 | 3 | 10.6 | 11.5 | 12.1 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.9 | 57 | 46.5 | 47.4 | 47.6 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.5 | 3 | 0.0 | 1.2 | 3.8 | 0.0 | - | 0 |
| plan, placements: discover | 27.9 | 26 | 26.9 | 28.1 | 28.5 | 1.0 | 1.0, 1.0, 0.9, 0.9, 0.9 | 0 |
| plan, placements: check | 32.2 | 17 | 14.3 | 15.9 | 16.6 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 35.1 | 6 | 16.8 | 18.5 | 19.0 | 0.8 | 0.8, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 36.0 | 72 | 55.1 | 56.9 | 57.3 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.2 | 0 |
| plan 1, read | 48.0 | 24 | 0.0 | 2.6 | 6.0 | 0.0 | - | 0 |
| reduce 1 | 51.9 | 21 | 2.6 | 5.8 | 7.4 | 0.1 | - | 0 |
| plain map | 55.4 | 44 | 20.1 | 23.3 | 24.8 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| plain map, read 1 | 62.7 | 6 | 0.0 | 3.2 | 6.1 | 0.0 | - | 0 |
| fold 2 | 63.6 | 2 | 0.0 | 3.3 | 6.2 | 0.0 | - | 0 |
| plan, placements: discover | 64.0 | 27 | 23.9 | 27.1 | 27.8 | 1.0 | 1.0, 1.0, 1.0, 0.9, 0.9 | 0 |
| plan, placements: check | 68.5 | 17 | 13.4 | 16.6 | 17.4 | 0.5 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 71.3 | 6 | 17.4 | 20.6 | 21.4 | 0.8 | 0.8, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 2 | 72.4 | 72 | 53.2 | 56.4 | 57.0 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.2 | 0 |
| plan 2, read | 84.3 | 24 | 0.0 | 3.2 | 8.5 | 0.0 | - | 0 |
| reduce 2 | 88.4 | 22 | 0.0 | 3.4 | 8.2 | 0.0 | - | 0 |
| plain map, read 2 | 92.0 | 6 | 0.0 | 3.3 | 8.1 | 0.0 | - | 0 |
| definition sets, re-read 1 | 92.9 | 2 | 3.8 | 7.2 | 11.6 | 0.7 | 0.7, 0.7, 0.6, 0.6, 0.5 | 0 |
| image 1 | 93.2 | 44 | 0.0 | 8.0 | 12.8 | 0.0 | - | 0 |
| judgment 1 | 100.5 | 138 | 71.5 | 77.7 | 86.1 | 4.6 | 4.6, 4.6, 4.6, 4.6, 4.6 | {'killed_memory': 20} |
| judgment 1, read | 123.5 | 3 | 0.0 | 7.2 | 14.4 | 0.0 | - | 0 |
| compiled comparison 1 | 124.1 | 4 | 0.0 | 15.3 | 22.5 | 0.0 | - | 0 |
| list 1 | 124.7 | 10 | 0.0 | 13.3 | 20.5 | 0.0 | - | 0 |
| publication | 126.3 | 4 | 0.0 | 14.8 | 22.2 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +5946 MiB (9750 -> 15696) at minute 124.5 to 124.6, during: compiled comparison 1
- +3915 MiB (4102 -> 8017) at minute 93.3 to 93.5, during: image 1
- +2057 MiB (13104 -> 15161) at minute 126.3 to 126.5, during: list 1, publication
- +1474 MiB (8068 -> 9542) at minute 124.1 to 124.3, during: compiled comparison 1
- +1064 MiB (6839 -> 7903) at minute 96.0 to 96.1, during: image 1
- +698 MiB (7370 -> 8068) at minute 124.0 to 124.1, during: judgment 1, read, compiled comparison 1
- +642 MiB (3460 -> 4102) at minute 93.1 to 93.3, during: definition sets, re-read 1, image 1
- +598 MiB (6371 -> 6969) at minute 123.5 to 123.6, during: judgment 1, judgment 1, read

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 11.1, survey, read: 4275 owned files, --owned paths: 189
- minute 17.4, survey, placements: rediscover: check: 9470 cuts asked, 1236 units, 11704920 answers received, 289243 held, 11415677 not read, 55180508 bytes held, close_observed 0.560 s
- minute 27.5, fold 1: 13832 movers, 653 stayers, 0 plan gaps, 8 fixed-point steps
- minute 35.1, plan, placements: rediscover: check: 1336 cuts asked, 1236 units, 1651296 answers received, 467764 held, 1183532 not read, 86208894 bytes held, close_observed 0.747 s
- minute 48.0, plan 1, read: 36449135 offers
- minute 63.6, fold 2: 13755 movers, 730 stayers, 0 plan gaps, 8 fixed-point steps
- minute 71.3, plan, placements: rediscover: check: 1246 cuts asked, 1236 units, 1540056 answers received, 425098 held, 1114958 not read, 78285776 bytes held, close_observed 0.720 s
- minute 84.3, plan 2, read: 36448217 offers
- minute 92.9, definition sets, re-read 1: for units that stay: 13 readers affected, 796 sites to look up
- minute 93.2, image 1: 151 units stay in it
- minute 100.5, judgment 1: 2204 files in the image, 13604 movers, 536987 sites
- minute 126.3, publication: exit 1: nothing is published: conflicts, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 11.6 | 1 | 0 | 63 to 63 |
| plan, placements: discover | 27.9 | 67 | 22 | 62 to 63 |
| plain map | 55.4 | 845 | 416 | 38 to 53 |
| judgment 1 | 100.5 | 955 | 1349 | 12 to 45 |
