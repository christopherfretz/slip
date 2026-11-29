09 §5.1 M3, §5.4: a stayer in the middle of a mixed block is wrapped in place
with `} namespace legacy {` before and `} namespace acme {` after, each on its
own line with the indentation of the token it binds to (two spaces here).
Pre-image: `a()`, `s()` (pinned by S3), and `b()` indented two spaces inside
`namespace legacy`.
Post-image: header renamed to `acme`; `s()` wrapped with two-space indentation.
Wrong edit: leaving `s()` in `acme` breaks `static_assert(legacy::s() == 2)`.
