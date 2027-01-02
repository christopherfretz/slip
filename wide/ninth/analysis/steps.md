| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 640 | 1,242 | 31.5 | 2.7 | 64 | 33 | - | - | - | - | - |
| survey, read | 10.7 | 56 | 1,242 | - | - | - | 647 | - | - | - | - | - |
| survey, placements: discover | 11.6 | 171 | 1,242 | 8.4 | 2.7 | 64 | 958 | - | - | - | - | - |
| survey, placements: check | 14.5 | 165 | 1,242 | 8.2 | 2.7 | 64 | 1053 | - | - | - | - | - |
| survey, placements: rediscover | 17.2 | 27 | 176 | 7.1 | 2.2 | 64 | 1061 | - | - | - | - | - |
| survey, with placements | 17.7 | 551 | 1,242 | 26.7 | 2.9 | 64 | 1066 | - | - | - | - | - |
| fold 1 | 26.9 | 23 | 1,242 | - | - | - | 1315 | - | - | - | - | - |
| plan, placements: discover | 27.3 | 230 | 1,242 | 11.4 | 2.8 | 64 | 1315 | - | - | - | - | - |
| plan 1 | 31.1 | 646 | 1,242 | 31.6 | 2.7 | 64 | 1328 | - | - | - | - | - |
| plan 1, read | 41.9 | 36 | 1,242 | - | - | - | 2810 | - | - | - | - | - |
| reduce 1 | 42.5 | 35 | 1,242 | - | - | 63 | 3929 | - | - | - | - | - |
| plain map | 43.1 | 384 | 1,242 | 19.0 | 3.1 | 64 | 3929 | - | - | - | - | - |
| plain map, read 1 | 49.5 | 2 | 1,242 | - | - | - | 4051 | - | - | - | - | - |
| image 1 | 49.5 | 30 | 6,036 | - | - | - | 7113 | - | - | - | - | - |
| judgment 1 | 50.0 | 2600 | 1,242 | 88.5 | 3.9 | 50 | 7114 | - | - | - | - | - |
| judgment 1, read | 93.3 | 156 | 1,242 | - | - | - | 8708 | - | - | - | - | - |
| compiled comparison 1 | 95.9 | 55 | 0 | - | - | - | 7618 | - | - | - | - | - |
| list 1 | 96.8 | 32 | - | - | - | - | 9488 | - | - | - | - | - |
| publication | 97.4 | 15 | - | - | - | - | 6671 | - | - | - | - | - |

last line of the log at minute 97.6

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| judgment, read | 1 | 155.5 | 155.5 |
| survey, read | 1 | 55.9 | 55.9 |
| compiled comparison | 1 | 54.7 | 54.7 |
| plan, read | 1 | 36.1 | 36.1 |
| reduce | 1 | 35.3 | 35.3 |
| list | 1 | 32.4 | 32.4 |
| image | 1 | 30.0 | 30.0 |
| fold | 1 | 23.3 | 23.3 |
| publication | 1 | 15.0 | 15.0 |
| plain map, read | 1 | 2.5 | 2.5 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 442 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 64 | 43.8 | 43.9 | 44.0 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.4 | 0 |
| survey, read | 10.7 | 5 | 0.0 | 0.6 | 3.8 | 0.0 | - | 0 |
| survey, placements: discover | 11.6 | 17 | 17.1 | 17.7 | 19.0 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.5 | 17 | 15.3 | 16.3 | 17.6 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.2 | 3 | 12.2 | 13.2 | 14.5 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.7 | 56 | 43.8 | 44.9 | 45.9 | 1.5 | 1.5, 1.5, 1.5, 1.5, 1.4 | 0 |
| fold 1 | 26.9 | 3 | 0.0 | 1.3 | 4.6 | 0.0 | - | 0 |
| plan, placements: discover | 27.3 | 23 | 24.4 | 25.7 | 27.0 | 0.9 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 31.1 | 64 | 47.9 | 49.2 | 50.1 | 1.7 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 41.9 | 4 | 0.0 | 2.7 | 6.7 | 0.0 | - | 0 |
| reduce 1 | 42.5 | 4 | 4.4 | 8.2 | 9.7 | 0.1 | - | 0 |
| plain map | 43.1 | 39 | 29.7 | 33.5 | 34.9 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| image 1 | 49.5 | 3 | 0.0 | 8.4 | 11.9 | 0.0 | - | 0 |
| judgment 1 | 50.0 | 260 | 53.7 | 60.7 | 71.0 | 3.3 | 3.3, 3.2, 3.2, 3.2, 3.1 | 0 |
| judgment 1, read | 93.3 | 16 | 0.0 | 8.7 | 23.3 | 0.0 | - | 0 |
| compiled comparison 1 | 95.9 | 6 | 0.0 | 9.7 | 24.3 | 0.0 | - | 0 |
| list 1 | 96.8 | 3 | 0.0 | 11.1 | 25.7 | 0.0 | - | 0 |
| publication | 97.4 | 2 | 0.0 | 7.5 | 22.1 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +3716 MiB (7617 -> 11333) at minute 97.1 to 97.3, during: list 1
- +2032 MiB (6614 -> 8646) at minute 49.7 to 49.9, during: image 1
- +1900 MiB (4714 -> 6614) at minute 49.6 to 49.7, during: image 1
- +1002 MiB (1327 -> 2329) at minute 41.7 to 41.9, during: plan 1, plan 1, read
- +837 MiB (8902 -> 9739) at minute 95.9 to 96.1, during: judgment 1, read, compiled comparison 1
- +786 MiB (3928 -> 4714) at minute 49.4 to 49.6, during: plain map, plain map, read 1, image 1
- +570 MiB (3363 -> 3933) at minute 42.9 to 43.1, during: reduce 1, plain map
- +467 MiB (2896 -> 3363) at minute 42.7 to 42.9, during: reduce 1

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 10.7, survey, read: 4276 owned files, --owned paths: 189
- minute 17.2, survey, placements: rediscover: check: 9408 cuts asked, 1242 units, 11684736 answers received, 289509 held, 11395227 not read, 55228296 bytes held, close_observed 0.436 s
- minute 26.9, fold 1: 14429 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 41.9, plan 1, read: 36613139 offers
- minute 49.5, image 1: 0 units stay in it
- minute 50.0, judgment 1: 2200 files in the image, 14429 movers, 656202 sites
- minute 50.0, judgment 1: verify estimate: 2.60 times the map's peak after 32 jobs (was 2.60)
- minute 95.9, compiled comparison 1: list of judgment 1: 0 items, 40.6 s, OUT/rounds/conflicts.judgment-1.json

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plain map | 43.1 | 14 | 16 | 63 to 63 |
| judgment 1 | 50.0 | 878 | 2461 | 37 to 50 |
