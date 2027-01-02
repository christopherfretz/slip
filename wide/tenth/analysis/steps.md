| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 666 | 1,342 | 30.6 | 2.9 | 64 | 35 | - | - | - | - | - |
| survey, read | 11.1 | 57 | 1,342 | - | - | - | 657 | - | - | - | - | - |
| survey, placements: discover | 12.1 | 175 | 1,342 | 8.0 | 2.8 | 64 | 972 | - | - | - | - | - |
| survey, placements: check | 15.0 | 170 | 1,342 | 7.9 | 2.8 | 64 | 1072 | - | - | - | - | - |
| survey, placements: rediscover | 17.8 | 28 | 176 | 7.2 | 2.2 | 64 | 1080 | - | - | - | - | - |
| survey, with placements | 18.3 | 572 | 1,342 | 25.8 | 3.0 | 64 | 1081 | - | - | - | - | - |
| fold 1 | 27.8 | 24 | 1,342 | - | - | - | 1330 | - | - | - | - | - |
| plan, placements: discover | 28.2 | 232 | 1,342 | 10.7 | 2.8 | 64 | 1330 | - | - | - | - | - |
| plan 1 | 32.1 | 653 | 1,342 | 30.0 | 2.9 | 64 | 1351 | - | - | - | - | - |
| plan 1, read | 43.0 | 36 | 1,342 | - | - | - | 2804 | - | - | - | - | - |
| reduce 1 | 43.6 | 35 | 1,342 | - | - | - | 4016 | - | - | - | - | - |
| plain map | 44.2 | 393 | 1,342 | 18.2 | 3.2 | 64 | 3826 | - | - | - | - | - |
| plain map, read 1 | 50.7 | 2 | 1,342 | - | - | - | 3939 | - | - | - | - | - |
| image 1 | 50.8 | 30 | 6,036 | - | - | - | 7011 | - | - | - | - | - |
| judgment 1 | 51.3 | 2699 | 1,342 | 86.0 | 4.3 | 55 | 7012 | - | - | - | - | - |
| judgment 1, read | 96.2 | 161 | 1,342 | - | - | - | 8665 | - | - | - | - | - |
| compiled comparison 1 | 98.9 | 57 | 0 | - | - | - | 7558 | - | - | - | - | - |
| list 1 | 99.9 | 30 | - | - | - | - | 9310 | - | - | - | - | - |
| publication | 100.4 | 15 | - | - | - | - | 6355 | - | - | - | - | - |

last line of the log at minute 100.6

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| judgment, read | 1 | 161.2 | 161.2 |
| survey, read | 1 | 57.2 | 57.2 |
| compiled comparison | 1 | 56.6 | 56.6 |
| plan, read | 1 | 35.8 | 35.8 |
| reduce | 1 | 35.1 | 35.1 |
| image | 1 | 30.2 | 30.2 |
| list | 1 | 29.7 | 29.7 |
| fold | 1 | 23.9 | 23.9 |
| publication | 1 | 15.4 | 15.4 |
| plain map, read | 1 | 2.3 | 2.3 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 449 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 67 | 43.8 | 43.8 | 46.6 | 1.5 | 1.5, 1.5, 1.4, 1.4, 1.3 | 0 |
| survey, read | 11.1 | 6 | 0.0 | 0.6 | 4.2 | 0.0 | - | 0 |
| survey, placements: discover | 12.1 | 17 | 14.5 | 15.1 | 16.6 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 15.0 | 17 | 16.1 | 17.1 | 18.7 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.8 | 3 | 11.1 | 12.1 | 13.7 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 18.3 | 57 | 44.6 | 45.6 | 46.9 | 1.6 | 1.6, 1.5, 1.5, 1.5, 1.4 | 0 |
| fold 1 | 27.8 | 3 | 0.0 | 1.3 | 5.0 | 0.0 | - | 0 |
| plan, placements: discover | 28.2 | 23 | 21.4 | 22.7 | 24.2 | 0.9 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 32.1 | 65 | 51.0 | 52.4 | 53.8 | 1.7 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 43.0 | 4 | 0.0 | 2.7 | 6.9 | 0.0 | - | 0 |
| reduce 1 | 43.6 | 3 | 0.0 | 3.8 | 7.6 | 0.0 | - | 0 |
| plain map | 44.2 | 40 | 28.3 | 32.2 | 33.9 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.1 | 0 |
| image 1 | 50.8 | 3 | 0.0 | 10.8 | 14.5 | 0.0 | - | 0 |
| judgment 1 | 51.3 | 269 | 53.1 | 59.9 | 72.6 | 3.3 | 3.3, 3.3, 3.2, 3.2, 3.1 | 0 |
| judgment 1, read | 96.2 | 17 | 0.0 | 8.5 | 23.2 | 0.0 | - | 0 |
| compiled comparison 1 | 98.9 | 6 | 0.0 | 9.6 | 24.4 | 0.0 | - | 0 |
| list 1 | 99.9 | 3 | 0.0 | 11.2 | 25.9 | 0.0 | - | 0 |
| publication | 100.4 | 2 | 0.0 | 7.3 | 22.1 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +3992 MiB (7045 -> 11037) at minute 51.1 to 51.2, during: image 1
- +3866 MiB (7557 -> 11423) at minute 100.1 to 100.3, during: list 1
- +1885 MiB (5160 -> 7045) at minute 50.9 to 51.1, during: image 1
- +1117 MiB (4043 -> 5160) at minute 50.7 to 50.9, during: plain map, plain map, read 1, image 1
- +1040 MiB (1350 -> 2390) at minute 42.9 to 43.1, during: plan 1, plan 1, read
- +1025 MiB (2902 -> 3927) at minute 43.9 to 44.1, during: reduce 1
- +1012 MiB (8666 -> 9678) at minute 98.9 to 99.1, during: judgment 1, read, compiled comparison 1
- +314 MiB (662 -> 976) at minute 14.9 to 15.0, during: survey, placements: discover, survey, placements: check

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 11.1, survey, read: 4276 owned files, --owned paths: 189
- minute 17.8, survey, placements: rediscover: check: 9408 cuts asked, 1342 units, 12625536 answers received, 289509 held, 12336027 not read, 56965350 bytes held, close_observed 0.444 s
- minute 27.8, fold 1: 14429 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 43.0, plan 1, read: 36613139 offers
- minute 50.8, image 1: 0 units stay in it
- minute 51.3, judgment 1: 2200 files in the image, 14429 movers, 656202 sites
- minute 51.3, judgment 1: verify estimate: 2.60 times the map's peak after 32 jobs (was 2.60)
- minute 98.9, compiled comparison 1: list of judgment 1: 0 items, 41.3 s, OUT/rounds/conflicts.judgment-1.json

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plain map | 44.2 | 41 | 20 | 62 to 63 |
| judgment 1 | 51.3 | 926 | 2591 | 36 to 56 |
