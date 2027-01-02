| Step | Clang: units | CPU, min | CPU s a unit | Largest worker, MiB | Added: units | CPU, min | CPU s a unit | Largest worker, MiB |
|---|---|---|---|---|---|---|---|---|
| survey | 1,242 | 668.6 | 32.3 | 1,512 | 100 | 15.3 | 9.2 | 1,009 |
| survey, placements: discover | 1,242 | 175.6 | 8.5 | 908 | 100 | 4.4 | 2.6 | 353 |
| survey, placements: check | 1,242 | 171.0 | 8.3 | 493 | 100 | 4.9 | 2.9 | 417 |
| survey, placements: rediscover | 176 | 21.1 | 7.2 | 554 | 0 | 0.0 | 0.0 | 0 |
| survey, with placements | 1,242 | 565.0 | 27.3 | 1,594 | 100 | 12.1 | 7.2 | 962 |
| plan, placements: discover | 1,242 | 234.0 | 11.3 | 952 | 100 | 6.0 | 3.6 | 535 |
| plan 1 | 1,242 | 657.1 | 31.7 | 1,880 | 100 | 13.2 | 7.9 | 957 |
| plain map | 1,242 | 396.2 | 19.1 | 1,212 | 100 | 10.8 | 6.5 | 817 |
| judgment 1 | 1,242 | 1880.4 | 90.8 | 3,377 | 100 | 43.2 | 25.9 | 2,287 |
| **all** | | **4769** | | | | **110** | | |

The dearest added units in the last step: `see-CodeGen.cpp` 107 s, 2287 MiB, `see-Analysis.cpp` 88 s, 1954 MiB, `see-Transforms-IPO.cpp` 84 s, 1518 MiB, `see-ExecutionEngine-Orc.cpp` 65 s, 1449 MiB, `see-Passes.cpp` 65 s, 1654 MiB
