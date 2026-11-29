09 §5.3, §9.3: a member that is a whole macro invocation (its first and last
tokens are the invocation's first and last file tokens) is wrapped at tier 0 on
either side of the invocation without touching the macro definition.
Pre-image: owned macro `DEFINE_STAYER()` expands to `legacy::stayer()` (pinned
by S3) between movers `m1` and `m2`.
Post-image: `DEFINE_STAYER()` is wrapped in `legacy`. Wrong edit: leaving it in
`acme` breaks `static_assert(legacy::stayer() == 9)`.
