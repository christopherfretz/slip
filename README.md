# Evidence: LLVM's `support` closure from `llvm` to `mason`, one trial run

- Tree: 2bd3359abafc05c6a13d37c9572b1dc6fef5b32d, a joint TRIAL tree, not main.
- Source: 409 commands, 396 of them C++ with g++ 13.3 at gnu++23 (libstdc++ 13), read at clang compatibility level 22. The source is changed in three headers so that clang reads it at C++23 (definitions moved, one include added): `three-headers.patch`.
- Run: judged engine, closed world, empty destination. Stop reason `refusal_free`, exit 0, two judgments, 1,749 s.
- Result: 7,688 of 7,698 names moved, 10 stay by the plan, 846 files changed, no stay from a judgment.
- Machine code of source and image compared for 388 of 398 readers: 388 equal. The other 10 read no changed file.
- 374 of the 398 readers were accepted by a record comparison that lets equal undecided rows pass. It is known to let wrong images through when the destination has code. The comparison of the machine code judged them here.
- Not in this run: the rule for namespaces found through arguments. It was switched off.
- Afterwards the published tree was built as a whole with the same compiler: all 409 commands compile and `SupportTests` gives 1,350 tests, 1,339 passed, 0 failed, 11 skipped, the same names as before. The 21 generated files are as the patch writes them; their generators were not run.

`final.patch.gz` holds the published patch: 993,952 bytes unpacked, sha256 69e0ec29cb6f0cfeb90811a9fbacda1e8f32bbb9fdb9d3932493fc6242850f3a. `summary-short.json` is an extract of the summary, `log-tail.txt` the end of the log. `SRC` stands for the source folder.

`RECIPE.md` says how the run was made, with `cut-commands.py`, `compiler-wrapper.sh` and `sides.txt`.

`undecided-by-place.md` lists the undecided rows of 23 readers by kind and by place in the source, made with `undecided-by-place.py` from a `slip verify` report.
