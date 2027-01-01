| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 676 | 1,242 | 33.4 | 2.7 | 64 | 33 | - | - | - | - | - |
| survey, read | 11.3 | 56 | 1,242 | - | - | - | 644 | - | - | - | - | - |
| survey, placements: discover | 12.2 | 177 | 1,242 | 8.7 | 2.7 | 64 | 954 | - | - | - | - | - |
| survey, placements: check | 15.2 | 172 | 1,242 | 8.4 | 2.8 | 64 | 1048 | - | - | - | - | - |
| survey, placements: rediscover | 18.1 | 28 | 176 | 7.4 | 2.2 | 64 | 1056 | - | - | - | - | - |
| survey, with placements | 18.5 | 565 | 1,242 | 27.5 | 2.8 | 64 | 1056 | - | - | - | - | - |
| fold 1 | 27.9 | 23 | 1,242 | - | - | - | 1285 | - | - | - | - | - |
| plan, placements: discover | 28.3 | 242 | 1,242 | 11.9 | 3.0 | 64 | 1285 | - | - | - | - | - |
| plan 1 | 32.4 | 675 | 1,242 | 33.2 | 2.9 | 64 | 1308 | - | - | - | - | - |
| plan 1, read | 43.6 | 36 | 1,242 | - | - | - | 3066 | - | - | - | - | - |
| reduce 1 | 44.2 | 37 | 1,242 | - | - | - | 4196 | - | - | - | - | - |
| plain map | 44.9 | 406 | 1,242 | 18.1 | 3.2 | 63 | 4019 | - | - | - | - | - |
| plain map, read 1 | 51.6 | 2 | 1,242 | - | - | - | 4301 | - | - | - | - | - |
| fold 2 | 51.6 | 26 | 1,242 | - | - | 64 | 4122 | - | - | - | - | - |
| plan, placements: discover | 52.1 | 241 | 1,242 | 11.9 | 3.0 | 64 | 3873 | - | - | - | - | - |
| plan, placements: check | 56.1 | 154 | 1,242 | 7.6 | 2.8 | 64 | 3813 | - | - | - | - | - |
| plan 2 | 58.7 | 695 | 1,242 | 33.7 | 2.9 | 64 | 3697 | - | - | - | - | - |
| plan 2, read | 70.2 | 37 | 1,242 | - | - | - | 5488 | - | - | - | - | - |
| reduce 2 | 70.9 | 38 | 1,242 | - | - | - | 5784 | - | - | - | - | - |
| plain map, read 2 | 71.5 | 4 | 1,242 | - | - | - | 5785 | - | - | - | - | - |
| definition sets, re-read 1 | 71.6 | 11 | 1 | 11.2 | 1.0 | 1 | 5785 | - | - | - | - | - |
| image 1 | 71.8 | 447 | 170,640 | - | - | - | 9504 | - | - | - | - | - |
| judgment 1 | 79.2 | 1726 | 1,242 | 30.0 | 6.4 | 34 | 9504 | - | - | - | - | - |
| judgment 1, read | 108.0 | 71 | 1,242 | - | - | - | 11188 | - | - | - | - | - |
| compiled comparison 1 | 109.1 | 34 | 0 | - | - | - | 8965 | - | - | - | - | - |
| list 1 | 109.7 | 31 | - | - | - | - | 8514 | - | - | - | - | - |
| publication | 110.2 | 14 | - | - | - | - | 5555 | - | - | - | - | - |

last line of the log at minute 110.5

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| image | 1 | 446.6 | 446.6 |
| reduce | 2 | 75.6 | 38.4 |
| plan, read | 2 | 73.7 | 37.2 |
| judgment, read | 1 | 70.8 | 70.8 |
| survey, read | 1 | 56.2 | 56.2 |
| fold | 2 | 48.9 | 25.7 |
| compiled comparison | 1 | 33.6 | 33.6 |
| list | 1 | 31.2 | 31.2 |
| publication | 1 | 13.7 | 13.7 |
| plain map, read | 2 | 5.9 | 3.8 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 858 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 68 | 44.0 | 44.0 | 45.1 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.4 | 0 |
| survey, read | 11.3 | 6 | 0.0 | 0.6 | 4.9 | 0.0 | - | 0 |
| survey, placements: discover | 12.2 | 17 | 15.2 | 15.8 | 18.1 | 0.8 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 15.2 | 18 | 15.2 | 16.2 | 18.5 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 18.1 | 2 | 13.4 | 14.5 | 16.8 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 18.5 | 57 | 46.1 | 47.1 | 49.2 | 1.6 | 1.6, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.9 | 2 | 0.0 | 1.2 | 5.6 | 0.0 | - | 0 |
| plan, placements: discover | 28.3 | 24 | 22.6 | 23.9 | 26.1 | 1.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan 1 | 32.4 | 68 | 53.4 | 54.7 | 56.7 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 43.6 | 3 | 0.0 | 2.9 | 7.9 | 0.0 | - | 0 |
| reduce 1 | 44.2 | 4 | 0.0 | 4.0 | 8.5 | 0.0 | - | 0 |
| plain map | 44.9 | 41 | 23.8 | 27.9 | 30.7 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.1 | 0 |
| fold 2 | 51.6 | 3 | 3.6 | 7.7 | 10.2 | 0.1 | - | 0 |
| plan, placements: discover | 52.1 | 25 | 28.8 | 32.9 | 35.0 | 1.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan, placements: check | 56.1 | 16 | 14.3 | 18.1 | 20.7 | 0.8 | 0.5, 0.5, 0.4, 0.4, 0.4 | 0 |
| plan 2 | 58.7 | 69 | 51.9 | 55.7 | 60.9 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 2, read | 70.2 | 4 | 0.0 | 5.3 | 13.8 | 0.0 | - | 0 |
| reduce 2 | 70.9 | 4 | 0.0 | 5.7 | 13.6 | 0.0 | - | 0 |
| definition sets, re-read 1 | 71.6 | 2 | 0.2 | 6.2 | 14.1 | 0.2 | 0.5 | 0 |
| image 1 | 71.8 | 45 | 0.0 | 11.6 | 19.5 | 0.0 | - | 0 |
| judgment 1 | 79.2 | 173 | 22.8 | 32.1 | 53.9 | 3.0 | 3.0, 2.8, 2.7, 2.5, 2.5 | 0 |
| judgment 1, read | 108.0 | 7 | 0.0 | 10.9 | 33.7 | 0.0 | - | 0 |
| compiled comparison 1 | 109.1 | 3 | 0.0 | 11.0 | 33.7 | 0.0 | - | 0 |
| list 1 | 109.7 | 3 | 0.0 | 8.8 | 31.5 | 0.0 | - | 0 |
| publication | 110.2 | 2 | 0.0 | 8.3 | 44.4 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +4442 MiB (7434 -> 11876) at minute 71.9 to 72.1, during: image 1
- +1354 MiB (1307 -> 2661) at minute 43.6 to 43.7, during: plan 1, plan 1, read
- +1127 MiB (6307 -> 7434) at minute 71.8 to 71.9, during: definition sets, re-read 1, image 1
- +1064 MiB (9971 -> 11035) at minute 74.4 to 74.6, during: image 1
- +979 MiB (3696 -> 4675) at minute 70.1 to 70.3, during: plan 2, plan 2, read
- +964 MiB (3171 -> 4135) at minute 44.6 to 44.7, during: reduce 1
- +685 MiB (10369 -> 11054) at minute 108.6 to 108.8, during: judgment 1, read
- +532 MiB (9439 -> 9971) at minute 72.6 to 72.8, during: image 1

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 11.3, survey, read: 4276 owned files, --owned paths: 189
- minute 18.1, survey, placements: rediscover: check: 9470 cuts asked, 1242 units, 11761740 answers received, 289571 held, 11472169 not read, 52924100 bytes held, close_observed 0.437 s
- minute 27.9, fold 1: 14495 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 43.6, plan 1, read: 36620672 offers
- minute 51.6, fold 2: 14494 movers, 1 stayers, 0 plan gaps, 1 fixed-point steps
- minute 56.1, plan, placements: check: check: 2 cuts asked, 1242 units, 2484 answers received, 2 held, 2482 not read, 416 bytes held, close_observed 0.000 s
- minute 70.2, plan 2, read: 36620671 offers
- minute 71.6, definition sets, re-read 1: for units that stay: 1 readers affected, 126 sites to look up
- minute 71.8, image 1: 64 units stay in it
- minute 79.2, judgment 1: 2207 files in the image, 14430 movers, 563523 sites
- minute 109.1, compiled comparison 1: list of judgment 1: 6723 items, 26.1 s, OUT/rounds/conflicts.judgment-1.json
- minute 110.2, publication: exit 1: nothing is published: conflicts, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 12.2 | 14 | 2 | 63 to 63 |
| plan, placements: discover | 28.3 | 24 | 12 | 63 to 63 |
| plain map | 44.9 | 846 | 372 | 49 to 63 |
| judgment 1 | 79.2 | 883 | 1604 | 16 to 35 |
