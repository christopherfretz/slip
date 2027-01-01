| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 644 | 1,242 | 31.8 | 2.8 | 64 | 33 | - | - | - | - | - |
| survey, read | 10.8 | 56 | 1,242 | - | - | 64 | 646 | - | - | - | - | - |
| survey, placements: discover | 11.7 | 172 | 1,242 | 8.5 | 2.6 | 64 | 958 | - | - | - | - | - |
| survey, placements: check | 14.6 | 167 | 1,242 | 8.2 | 2.9 | 64 | 1053 | - | - | - | - | - |
| survey, placements: rediscover | 17.3 | 27 | 176 | 7.2 | 2.2 | 64 | 1061 | - | - | - | - | - |
| survey, with placements | 17.8 | 552 | 1,242 | 26.8 | 2.9 | 64 | 1066 | - | - | - | - | - |
| fold 1 | 27.0 | 23 | 1,242 | - | - | - | 1304 | - | - | - | - | - |
| plan, placements: discover | 27.4 | 224 | 1,242 | 11.1 | 2.7 | 64 | 1304 | - | - | - | - | - |
| plan 1 | 31.1 | 630 | 1,242 | 31.1 | 2.7 | 64 | 1317 | - | - | - | - | - |
| plan 1, read | 41.6 | 36 | 1,242 | - | - | - | 2809 | - | - | - | - | - |
| reduce 1 | 42.2 | 35 | 1,242 | - | - | - | 4037 | - | - | - | - | - |
| plain map | 42.8 | 382 | 1,242 | 18.9 | 3.2 | 64 | 3913 | - | - | - | - | - |
| plain map, read 1 | 49.1 | 2 | 1,242 | - | - | - | 4139 | - | - | - | - | - |
| image 1 | 49.2 | 30 | 6,036 | - | - | - | 7162 | - | - | - | - | - |
| judgment 1 | 49.7 | 2742 | 1,242 | 86.7 | 4.1 | 47 | 7162 | - | - | - | - | - |
| judgment 1, read | 95.4 | 165 | 1,242 | - | - | - | 10059 | - | - | - | - | - |
| compiled comparison 1 | 98.2 | 56 | 0 | - | - | - | 8313 | - | - | - | - | - |
| list 1 | 99.1 | 46 | - | - | - | - | 7563 | - | - | - | - | - |
| publication | 99.8 | 13 | - | - | - | - | 7052 | - | - | - | - | - |

last line of the log at minute 100.0

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| judgment, read | 1 | 165.3 | 165.3 |
| compiled comparison | 1 | 55.7 | 55.7 |
| survey, read | 1 | 55.5 | 55.5 |
| list | 1 | 45.9 | 45.9 |
| plan, read | 1 | 35.6 | 35.6 |
| reduce | 1 | 34.7 | 34.7 |
| image | 1 | 30.5 | 30.5 |
| fold | 1 | 23.0 | 23.0 |
| publication | 1 | 12.8 | 12.8 |
| plain map, read | 1 | 2.4 | 2.4 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 463 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 64 | 43.7 | 43.7 | 43.3 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 10.8 | 6 | 3.6 | 4.2 | 5.1 | 0.1 | - | 0 |
| survey, placements: discover | 11.7 | 18 | 16.2 | 16.9 | 17.7 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 16 | 14.6 | 15.6 | 16.4 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.3 | 3 | 10.8 | 11.9 | 12.7 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.8 | 55 | 45.9 | 47.0 | 47.5 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.0 | 2 | 0.0 | 1.2 | 4.1 | 0.0 | - | 0 |
| plan, placements: discover | 27.4 | 23 | 20.7 | 22.0 | 22.8 | 0.8 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 31.1 | 63 | 48.7 | 50.0 | 50.5 | 1.7 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 41.6 | 3 | 0.0 | 2.7 | 6.2 | 0.0 | - | 0 |
| reduce 1 | 42.2 | 4 | 0.0 | 3.9 | 6.9 | 0.0 | - | 0 |
| plain map | 42.8 | 38 | 31.1 | 35.1 | 36.0 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| image 1 | 49.2 | 3 | 0.0 | 8.5 | 11.5 | 0.0 | - | 0 |
| judgment 1 | 49.7 | 274 | 49.7 | 56.7 | 73.5 | 3.3 | 3.3, 3.3, 3.2, 3.2, 3.0 | 0 |
| judgment 1, read | 95.4 | 17 | 0.0 | 9.8 | 60.4 | 0.0 | - | 0 |
| compiled comparison 1 | 98.2 | 5 | 0.0 | 10.4 | 31.9 | 0.0 | - | 0 |
| list 1 | 99.1 | 5 | 0.0 | 8.1 | 28.1 | 0.0 | - | 0 |
| publication | 99.8 | 1 | 0.0 | 7.4 | 27.5 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +2280 MiB (6456 -> 8736) at minute 49.4 to 49.6, during: image 1
- +1687 MiB (4769 -> 6456) at minute 49.2 to 49.4, during: image 1
- +1213 MiB (1316 -> 2529) at minute 41.6 to 41.7, during: plan 1, plan 1, read
- +1096 MiB (2912 -> 4008) at minute 42.6 to 42.7, during: reduce 1
- +857 MiB (3912 -> 4769) at minute 49.1 to 49.2, during: plain map, plain map, read 1, image 1
- +500 MiB (8947 -> 9447) at minute 96.8 to 96.9, during: judgment 1, read
- +420 MiB (8527 -> 8947) at minute 96.6 to 96.8, during: judgment 1, read
- +386 MiB (10058 -> 10444) at minute 98.1 to 98.3, during: judgment 1, read, compiled comparison 1

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 10.8, survey, read: 4276 owned files, --owned paths: 189
- minute 17.3, survey, placements: rediscover: check: 9408 cuts asked, 1242 units, 11684736 answers received, 289509 held, 11395227 not read, 55228296 bytes held, close_observed 0.427 s
- minute 27.0, fold 1: 14429 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 41.6, plan 1, read: 36604446 offers
- minute 49.2, image 1: 0 units stay in it
- minute 49.7, judgment 1: 2200 files in the image, 14429 movers, 654028 sites
- minute 98.2, compiled comparison 1: list of judgment 1: 230 items, 41.6 s, OUT/rounds/conflicts.judgment-1.json
- minute 99.8, publication: exit 1: nothing is published: conflicts, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plain map | 42.8 | 40 | 30 | 62 to 63 |
| judgment 1 | 49.7 | 872 | 2572 | 33 to 48 |
