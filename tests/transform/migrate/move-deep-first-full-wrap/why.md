09 §5.1 M4: M4's omission of the leading wrap half applies only when the run's
innermost opening is the root's opening; for a run deeper than the root opening
(`namespace a {` inside `namespace legacy {`), the full wrap is always written,
leaving an empty `namespace acme { namespace a { } }`.
Pre-image: `s()` (pinned by S3) is the first member of `namespace a` inside
`namespace legacy`, followed by `m()`.
Post-image: `namespace legacy` renames to `acme` and the full wrap precedes `s()`.
Wrong edit: leaving `s()` in `acme` breaks `static_assert(legacy::a::s() == 1)`.
