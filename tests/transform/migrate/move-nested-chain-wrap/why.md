09 §5.1 M3: wrapping a stayer inside two nested openings (`namespace legacy {`
and `namespace a {`) closes both with `} }` and reopens both headers on one
line (`} } namespace legacy { namespace a {` and the `acme` reverse).
Pre-image: `m1`, `s` (pinned by S3), `m2` inside `namespace legacy { namespace a {`.
Post-image: two braces close both openings and reopen both headers around `s`.
Wrong edit: closing only one brace puts `namespace legacy` inside `acme` and
breaks `static_assert(legacy::a::s() == 2)`.
