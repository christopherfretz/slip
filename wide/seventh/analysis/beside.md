| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Sixth: from minute | Sixth: wall, s | Sixth: CPU s a unit | Wall / sixth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 644 | 31.8 | 64 | 33 | 0.0 | 646 | 31.8 | 1.00 |
| survey, read | 10.8 | 56 | - | 64 | 646 | 10.8 | 56 | - | 1.00 |
| survey, placements: discover | 11.7 | 172 | 8.5 | 64 | 958 | 11.7 | 171 | 8.4 | 1.01 |
| survey, placements: check | 14.6 | 167 | 8.2 | 64 | 1053 | 14.6 | 166 | 8.1 | 1.01 |
| survey, placements: rediscover | 17.3 | 27 | 7.2 | 64 | 1061 | 17.3 | 27 | 7.1 | 1.00 |
| survey, with placements | 17.8 | 552 | 26.8 | 64 | 1066 | 17.8 | 555 | 26.8 | 0.99 |
| fold 1 | 27.0 | 23 | - | - | 1304 | 27.1 | 23 | - | 1.00 |
| plan, placements: discover | 27.4 | 224 | 11.1 | 64 | 1304 | 27.4 | 224 | 11.0 | 1.00 |
| plan 1 | 31.1 | 630 | 31.1 | 64 | 1317 | 31.2 | 638 | 31.3 | 0.99 |
| plan 1, read | 41.6 | 36 | - | - | 2809 | 41.8 | 36 | - | 1.00 |
| reduce 1 | 42.2 | 35 | - | - | 4037 | 42.4 | 35 | - | 1.00 |
| plain map | 42.8 | 382 | 18.9 | 64 | 3913 | 43.0 | 399 | 17.8 | 0.96 |
| plain map, read 1 | 49.1 | 2 | - | - | 4139 | 49.6 | 2 | - | 1.00 |
| image 1 | 49.2 | 30 | - | - | 7162 | 68.8 | 445 | - | 0.07 |
| judgment 1 | 49.7 | 2742 | 86.7 | 47 | 7162 | 76.2 | 2932 | 60.6 | 0.94 |
| judgment 1, read | 95.4 | 165 | - | - | 10059 | - | - | - | - |
| compiled comparison 1 | 98.2 | 56 | - | - | 8313 | - | - | - | - |
| list 1 | 99.1 | 46 | - | - | 7563 | - | - | - | - |
| publication | 99.8 | 13 | - | - | 7052 | - | - | - | - |
| fold 2 (sixth only) | - | - | - | - | - | 49.6 | 26 | - | - |
| plan, placements: discover (sixth only) | - | - | - | - | - | 50.1 | 227 | 11.2 | - |
| plan, placements: check (sixth only) | - | - | - | - | - | 53.9 | 148 | 7.4 | - |
| plan 2 (sixth only) | - | - | - | - | - | 56.3 | 662 | 31.9 | - |
| plan 2, read (sixth only) | - | - | - | - | - | 67.4 | 36 | - | - |
| reduce 2 (sixth only) | - | - | - | - | - | 68.0 | 38 | - | - |
| plain map, read 2 (sixth only) | - | - | - | - | - | 68.6 | 3 | - | - |
| definition sets, re-read 1 (sixth only) | - | - | - | - | - | 68.7 | 11 | 11.4 | - |

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 36.3 | 38 | 2.2 | 47.7 |
| 2 to 4 | 36.0 | 44 | 3.2 | 56.6 |
| 4 to 6 | 37.6 | 47 | 2.8 | 52.2 |
| 6 to 8 | 38.3 | 41 | 2.8 | 56.7 |
| 8 to 10 | 39.9 | 42 | 2.7 | 50.3 |
| 10 to 12 | 39.2 | 41 | 2.8 | 53.3 |
| 12 to 14 | 42.2 | 45 | 3.3 | 53.8 |
| 14 to 16 | 40.5 | 44 | 2.9 | 51.8 |
| 16 to 18 | 42.2 | 44 | 3.3 | 54.9 |
| 18 to 20 | 42.9 | 45 | 3.2 | 55.2 |
| 20 to 22 | 38.7 | 40 | 3.2 | 52.8 |
| 22 to 24 | 43.5 | 46 | 2.8 | 51.9 |
| 24 to 26 | 41.5 | 43 | 2.6 | 51.6 |
| 26 to 28 | 43.5 | 46 | 2.7 | 53.5 |
| 28 to 30 | 41.0 | 44 | 2.6 | 51.7 |
| 30 to 32 | 41.4 | 43 | 2.8 | 54.5 |
| 32 to 34 | 40.5 | 43 | 2.5 | 53.6 |
| 34 to 36 | 40.3 | 42 | 2.7 | 56.1 |
| 36 to 38 | 42.7 | 45 | 2.7 | 52.2 |
| 38 to 40 | 44.0 | 47 | 2.4 | 51.4 |
| 40 to 42 | 44.8 | 47 | 3.0 | 50.8 |
| 42 to 44 | 33.7 | 40 | 3.0 | 54.2 |
| 44 to 46 | 8.6 | 22 | 3.0 | 42.4 |

workers in the judgment: mean 39.3, most 47; top process 11.0 GiB; all processes 56.7 GiB (sampled, whole run)
