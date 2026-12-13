# Physical locations for diagnostics from a judged post-image

`pre.cpp` is Clang-clean. `post.cpp` changes only the first use of
`legacy::present` to `legacy::missing`. Kiln at `9ab0b8f27` reports
`same.cpp:77:30: no member named 'missing' in namespace 'legacy'` in the
Slip map shard. Both use sites have that same presumed position because
of the two `#line` directives. Changing only the second use produces the
same diagnostic text and presumed position. Real migration patches can
also insert `#line` directives.

`FrontEndReport::first_error.at` exposes the presumed `Position`.
`FrontEnd::diags` provides counts and active captures, but does not expose
the physical source location of an emitted error from this parse.

Could the front-end report provide a typed physical location for an
error, including the actual file and byte range, alongside the presumed
position? A missing or macro-ambiguous physical destination would stay
unattributed. That lets the D-1 judge distinguish which candidate was
refuted without reversing `#line` or guessing from the diagnostic text.

To replay, put both inputs in a compilation database as separate
`clang++-19 -std=c++20 -c` commands, using absolute paths. Run
`slip parse --db compile_commands.json --store store -j 1`. Only the
post-image produces a diagnosed shard.
