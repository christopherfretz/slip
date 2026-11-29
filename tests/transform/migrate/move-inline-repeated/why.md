09 §5.1, §8: when a mixed block contains an `inline namespace`, `inline` is
repeated on every reopened header so both the staying view (`legacy::v1`) and
the moving view (`acme::v1`) remain inline.
Pre-image: `namespace legacy { inline namespace v1 { m1; s; m2; } }` with `s`
pinned by S3; callers look up `legacy::m1`, `legacy::s`, `legacy::m2` through
the inline namespace.
Post-image: both wrap halves repeat `inline namespace v1 {`. Wrong edit:
omitting `inline` on the `legacy` reopening makes `legacy::s()` fail to compile.
