# Notes and scripts that were on one machine only

- `notes/open-points.md`: open points by package that are in no package file or PR text.
- `notes/pin-spread.md`, `notes/pin-spread-data.txt`: one pinned friend splits a class from its operators, with the data of the run that showed it.
- `scripts/<number>-files/`: programs, generators, runners, counting scripts and patches of package WP-`<number>`, as they were left.

Read this before you use a script:
- They were written for one machine and one use. Paths were replaced by `$BUILD` (a scratch directory), `$NOTES`, `$NOTES_REPO` and `$ENV_FILE`; in Python
  and C++ that is plain text, so put your own path there. Nothing was run again after the replacement.
- `$BUILD/heavy.sh` and `$BUILD/heavy-first.sh` only queued heavy commands: leave the word out.
- Files over 60 KB, binaries and duplicates were left out. Stores, build trees and corpus copies no longer exist.
- Nothing here is a candidate for main. A patch says what was tried, not what is right.
- For WP-794 and WP-799 use `probes/equal-undecided-794-handover` and `probes/differing-rows-799-handover`: they hold the chosen files with a guide.
