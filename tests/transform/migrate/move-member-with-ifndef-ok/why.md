09 §5.3: a stayer member that contains preprocessing directives (`#ifndef NDEBUG`
inside a class body) is no refusal; the wrap inserts before and after the member
and copies nothing of its body.
Pre-image: `m1`, `struct WithGuard` (pinned by S3, containing `#ifndef NDEBUG`),
and `m2` in `namespace legacy`.
Post-image: `WithGuard` is wrapped cleanly in `legacy` with `#ifndef NDEBUG`
untouched. Wrong edit: refusing or moving `WithGuard` breaks
`static_assert(legacy::WithGuard::v == 2)`.
