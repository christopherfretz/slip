09 §5.1 M4: when a stayer run is the last thing before the root opening's
closing brace, the opening is renamed to `acme` and only the leading half
`} namespace legacy {` is inserted (no empty trailing `namespace acme { }`).
Pre-image: `m()` then `s()` (pinned by S3) in `namespace legacy`.
Post-image: `namespace acme {` then `m()`, then `} namespace legacy {`, then
`s()`. Wrong edit: leaving `s()` in `acme` breaks `static_assert(legacy::s() == 2)`.
