all of clang, twenty names renamed, 15 hand edits, tool main 19368c69db91 reviewed (front end 4e74e6cc8194), 1,242 units, 64 CPUs, one judgment: **THE RUN IS NOT OVER**: the judgment began at minute 49.7; 566 of 1,242 readers are judged at its minute 20

| | Sixth pass | This pass |
|---|---|---|
| Judgment began, minute | 76.2 | 49.7 |
| Stayers | 1 of 14,495 | 0 of 14,429 |
| Plan rounds before the image | 2 | 1 |
| Edits `image 1` started from | 13,276 | 6,036 |
| `image 1`, s | 445 | 30 |
| Top process at the start of the judgment, MiB | 8,754 | 7,162 |

*Reading:* hand edit 12 took away the one stayer, so the second plan round of the sixth pass (minutes 49.6 to 68.7) was not needed.


## At minute 20 of the judgment: 566 readers

| Readers | The image | Verdict of the comparison | Outcome digest |
|---|---|---|---|
| 552 | parses | mismatch | equal |
| 10 | parses | verified | equal |
| 2 | parses | mismatch | equal in the core |
| 1 | parses | none: the source's digest changed | equal |
| 1 | does not parse | none | unknown |

- **The run cannot publish any more as it is:** one image does not parse (`TransferTest.cpp:219`, `reference to 'Value' is ambiguous`).
- **`Gnu.cpp` has no verdict again, with the same two digests as in the sixth pass** (`82b14fb4ff63` in the map, `37c25f656f6a` in the job).
- Every worker process has judged exactly one reader.
- 35 to 40 workers run at once (sixth pass: at most 24).
