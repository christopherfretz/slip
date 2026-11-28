09 §5.1 M3, §8: a nested-form opening `namespace legacy::a::b {` is a single
opening with a single brace, so its wrap closes with one `}` and reopens with
the copied nested-form header.
Pre-image: `m1`, `s` (pinned by S3), `m2` inside `namespace legacy::a::b {`.
Post-image: one `}` per wrap half and `namespace legacy::a::b {` /
`namespace acme::a::b {`. Wrong edit: emitting three `}` fails to compile.
