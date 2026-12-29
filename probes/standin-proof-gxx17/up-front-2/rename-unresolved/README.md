# One unresolved satisfaction row

At Slip `00b31e18e13c`, Kiln `10fb7ab215fa` (unlanded and in rework),
run `sh reproduce.sh` in a clean copy of this directory with the release
`slip` on PATH, GCC 13.3 and libstdc++ 13. The script contains the exact
commands and generates the single-command database. It uses GNU++23 and
the same declared closed-world premise as [the stand-in](../REPORT.md).
It asks to write, so use a disposable copy if testing another revision.

CharInfo.cpp had the joint minimum of 15 unwaived satisfaction keys.
This reduction keeps its comparison on error_category pointers through
`<system_error>`. The independent function and its single call are the
only two proposed rename edits. The compiler accepts the reader. Slip
passes the spelling check and finds no residue, then exits 1 with
`not_verified` and writes nothing.

Of 172 indeterminate rows only one is unwaived. R3 reports
`unaccounted substitution/row-unresolved` at libstdc++ 13
`compare:529:15` for
`std::__detail::__3way_builtin_ptr_cmp<const std::_V2::error_category *, const std::_V2::error_category *>`.
Its key begins `13e123453119`, the same key as in CharInfo.cpp.
The source and image digests are equal. [Full report](report.json) and
[command output](rename.log) omit the local directory prefix.
