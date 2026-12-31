| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | First section: wall, s; CPU s a unit | Wall / 4 x section |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 665 | 1,224 | 33.4 | 2.8 | 64 | 29 | 196; 36.1 | 0.85 |
| survey, read | 11.1 | 32 | 1,224 | - | - | - | 540 | 8.8; - | 0.91 |
| survey, placements: discover | 11.7 | 176 | 1,224 | 8.8 | 2.7 | 64 | 843 | 56; 10.1 | 0.79 |
| survey, placements: check | 14.6 | 170 | 1,224 | 8.5 | 2.7 | 64 | 938 | 50; 9.2 | 0.85 |
| survey, placements: rediscover | 17.4 | 28 | 174 | 7.4 | 2.2 | 64 | 946 | 5; 5.2 | - |
| survey, with placements | 17.9 | 571 | 1,224 | 28.0 | 2.9 | 64 | 951 | 156; 28.6 | 0.92 |
| fold 1 | 27.4 | 23 | 1,224 | - | - | - | 1180 | 8.2; - | 0.70 |
| plan, placements: discover | 27.8 | 283 | 1,224 | 14.0 | 3.0 | 64 | 1534 | 73; 13.7 | 0.97 |
| plan, placements: check | 32.5 | 168 | 1,224 | 8.4 | 2.7 | 64 | 1705 | 50; 9.4 | 0.84 |
| plan, placements: rediscover | 35.3 | 66 | 283 | 11.9 | 2.7 | 64 | 1734 | 8; 5.2 | - |
| plan 1 | 36.4 | 720 | 1,224 | 35.0 | 2.9 | 64 | 1735 | 171; 31.7 | 1.05 |
| plan 1, read | 48.4 | 252 | 1,224 | - | - | - | 3015 | 7.4; - | 8.53 |
| reduce 1 | 52.6 | 210 | 1,224 | - | - | - | 3747 | 5.8; - | 8.98 |
| plain map | 56.1 | 436 | 1,224 | 15.2 | 3.7 | 52 | 3747 | 128; 23.8 | 0.85 |
| plain map, read 1 | 63.4 | 62 | 1,224 | - | - | - | 3747 | 3.3; - | 4.70 |
| fold 2 | 64.4 | 25 | 1,224 | - | - | - | 3681 | 8.2; - | 0.77 |
| plan, placements: discover | 64.8 | 282 | 1,224 | 13.9 | 3.0 | 64 | 3681 | 75; 13.7 | 0.94 |
| plan, placements: check | 69.5 | 166 | 1,224 | 8.3 | 2.7 | 64 | 3681 | 50; 9.4 | 0.83 |
| plan, placements: rediscover | 72.3 | 69 | 308 | 11.5 | 2.9 | 64 | 3681 | 9; 5.2 | - |
| plan 2 | 73.5 | 717 | 1,224 | 34.6 | 2.9 | 64 | 3681 | 172; 31.6 | 1.04 |
| plan 2, read | 85.4 | 250 | 1,224 | - | - | - | 3681 | 7.4; - | 8.45 |
| reduce 2 | 89.6 | 205 | 1,224 | - | - | - | 3877 | 5.8; - | 8.76 |
| plain map, read 2 | 93.0 | 57 | 1,224 | - | - | - | 3877 | 3.3; - | 4.30 |
| fold 3 | 94.0 | 28 | 1,224 | - | - | - | 3879 | 8.2; - | 0.85 |
| plan, placements: discover | 94.4 | 312 | 1,224 | 10.7 | 3.1 | 64 | 3879 | 75; 13.7 | 1.04 |
| plan, placements: check | 99.6 | 165 | 1,224 | 8.3 | 2.7 | 64 | 3879 | 50; 9.4 | 0.83 |
| plan, placements: rediscover | 102.3 | 68 | 308 | 11.5 | 2.8 | 64 | 3879 | 9; 5.2 | - |
| plan 3 | 103.5 | 718 | 1,224 | 34.6 | 2.9 | 64 | 3879 | - | - |
| plan 3, read | 115.5 | 267 | 1,224 | - | - | - | 3885 | 7.4; - | 9.04 |
| reduce 3 | 119.9 | 216 | 1,224 | - | - | - | 3898 | 5.8; - | 9.21 |
| plain map, read 3 | 123.5 | 62 | 1,224 | - | - | - | 3898 | 3.3; - | 4.66 |
| definition sets, re-read 1 | 124.5 | 255 | 858 | 11.5 | 2.5 | 49 | 3898 | - | - |
| image 1 | 128.8 | 10 | 216,368 | - | - | - | 5487 | 2.1; - | 1.17 |
| publication | 128.9 | 7 | - | - | - | - | 5487 | 7.9; - | 0.22 |

last line of the log at minute 129.1

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s | First section, mean of one, s |
|---|---|---|---|---|
| plan, read | 3 | 770.1 | 267.4 | 7.4 |
| reduce | 3 | 630.5 | 215.5 | 5.8 |
| plain map, read | 3 | 181.4 | 62.4 | 3.3 |
| fold | 3 | 76.0 | 27.8 | 8.2 |
| survey, read | 1 | 32.2 | 32.2 | 8.8 |
| image | 1 | 10.0 | 10.0 | 2.1 |
| publication | 1 | 6.9 | 6.9 | 7.9 |
| compilers | 1 | 0.9 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 | 0.2 |
| steps file | 1 | 0.0 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 | 0.0 |
| all | | 1709 | | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 67 | 43.2 | 43.2 | 42.6 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 11.1 | 3 | 0.0 | 0.4 | 3.0 | 0.0 | - | 0 |
| survey, placements: discover | 11.7 | 18 | 17.4 | 17.9 | 18.5 | 0.7 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 17 | 13.3 | 14.1 | 14.7 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.4 | 3 | 11.2 | 12.1 | 12.7 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.9 | 57 | 46.2 | 47.1 | 47.4 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.4 | 2 | 0.0 | 1.2 | 3.8 | 0.0 | - | 0 |
| plan, placements: discover | 27.8 | 28 | 24.3 | 25.4 | 25.9 | 1.3 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 32.5 | 17 | 16.5 | 18.0 | 18.7 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 35.3 | 7 | 21.7 | 23.4 | 23.8 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 1 | 36.4 | 72 | 56.2 | 57.9 | 58.2 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 1, read | 48.4 | 25 | 0.0 | 2.9 | 6.5 | 0.0 | - | 0 |
| reduce 1 | 52.6 | 21 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| plain map | 56.1 | 43 | 17.8 | 21.4 | 23.0 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| plain map, read 1 | 63.4 | 7 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| fold 2 | 64.4 | 2 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| plan, placements: discover | 64.8 | 28 | 24.5 | 28.1 | 28.8 | 1.4 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 69.5 | 17 | 16.5 | 20.1 | 21.1 | 0.5 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 72.3 | 7 | 20.2 | 23.8 | 24.4 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 2 | 73.5 | 71 | 56.1 | 59.7 | 60.3 | 2.5 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 2, read | 85.4 | 25 | 0.0 | 3.6 | 8.7 | 0.0 | - | 0 |
| reduce 2 | 89.6 | 21 | 0.0 | 3.9 | 8.3 | 0.0 | - | 0 |
| plain map, read 2 | 93.0 | 6 | 0.0 | 3.8 | 8.2 | 0.0 | - | 0 |
| fold 3 | 94.0 | 2 | 0.0 | 3.8 | 8.3 | 0.0 | - | 0 |
| plan, placements: discover | 94.4 | 32 | 16.1 | 19.9 | 23.0 | 1.4 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 99.6 | 17 | 15.2 | 19.0 | 21.5 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 102.3 | 7 | 20.8 | 24.6 | 26.8 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 3 | 103.5 | 71 | 55.6 | 59.4 | 61.8 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 3, read | 115.5 | 27 | 0.0 | 3.8 | 10.0 | 0.0 | - | 0 |
| reduce 3 | 119.9 | 22 | 0.0 | 3.9 | 9.4 | 0.0 | - | 0 |
| plain map, read 3 | 123.5 | 6 | 0.0 | 3.8 | 9.3 | 0.0 | - | 0 |
| definition sets, re-read 1 | 124.5 | 25 | 12.6 | 16.4 | 20.8 | 0.7 | 0.7, 0.7, 0.7, 0.7, 0.7 | 0 |
| image 1 | 128.8 | 1 | 0.0 | 5.0 | 10.5 | 0.0 | - | 0 |
| publication | 128.9 | 1 | 0.0 | 5.4 | 10.9 | 0.0 | - | 0 |

The largest jumps of the top process between two samples:

- +1202 MiB (3899 -> 5101) at minute 128.6 to 128.8, during: definition sets, re-read 1, image 1
- +577 MiB (3066 -> 3643) at minute 53.9 to 54.1, during: reduce 1
- +385 MiB (5101 -> 5486) at minute 128.8 to 129.0, during: image 1, publication
- +359 MiB (1179 -> 1538) at minute 32.4 to 32.5, during: plan, placements: discover, plan, placements: check
- +307 MiB (540 -> 847) at minute 14.5 to 14.7, during: survey, placements: discover, survey, placements: check
- +233 MiB (1734 -> 1967) at minute 48.4 to 48.6, during: plan 1, plan 1, read
- +196 MiB (3680 -> 3876) at minute 90.9 to 91.1, during: reduce 2
- +173 MiB (1536 -> 1709) at minute 35.2 to 35.4, during: plan, placements: check, plan, placements: rediscover

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 11.1, survey, read: 4275 owned files, --owned paths: 189
- minute 17.4, survey, placements: rediscover: check: 9470 cuts asked, 1224 units, 11591280 answers received, 287454 held, 11303826 not read, 54843865 bytes held, close_observed 0.436 s
- minute 27.4, fold 1: 13790 movers, 586 stayers, 0 plan gaps, 8 fixed-point steps
- minute 35.3, plan, placements: rediscover: check: 1286 cuts asked, 1224 units, 1574064 answers received, 419448 held, 1154616 not read, 77550446 bytes held, close_observed 0.657 s
- minute 48.4, plan 1, read: 36011723 offers
- minute 64.4, fold 2: 13304 movers, 1072 stayers, 0 plan gaps, 8 fixed-point steps
- minute 72.3, plan, placements: rediscover: check: 1178 cuts asked, 1224 units, 1441872 answers received, 356248 held, 1085624 not read, 65997576 bytes held, close_observed 0.752 s
- minute 85.4, plan 2, read: 36008032 offers
- minute 94.0, fold 3: 13303 movers, 1073 stayers, 0 plan gaps, 8 fixed-point steps
- minute 102.3, plan, placements: rediscover: check: 1178 cuts asked, 1224 units, 1441872 answers received, 356248 held, 1085624 not read, 65997576 bytes held, close_observed 0.651 s
- minute 115.5, plan 3, read: 36008029 offers
- minute 124.5, definition sets, re-read 1: for units that stay: 859 readers affected, 46236 sites to look up
- minute 128.8, image 1: 203 units stay in it
- minute 128.9, publication: exit 1: nothing is published: pass_abandoned, 0 plan gaps

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 11.7 | 11 | 4 | 63 to 63 |
| plan, placements: discover | 27.8 | 4 | 1 | 63 to 63 |
| plain map | 56.1 | 839 | 413 | 37 to 53 |
| plan, placements: discover | 94.4 | 846 | 291 | 36 to 52 |
| definition sets, re-read 1 | 124.5 | 732 | 238 | 35 to 50 |
