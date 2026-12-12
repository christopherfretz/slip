# Group 2: a nested rule, `outer::legacy` to `outer::acme`

Rule: `--from outer::legacy --to outer::acme`. Policy: `k16` stays.

Expected: `outer::legacy::f16()` (a.cpp+122..140) spelled
`outer::acme::f16()`, `outer::legacy::k16()` kept, the opening split in place
(`namespace acme { f16 } namespace legacy { k16 } namespace acme { }`
inside `outer`).

Seen: Slip has no projection to ask in. `RequalSession::with_retained_openings`
and `with_split_segments` (and `respell_out_of_line_in_place`) rename selected
openings of the outermost namespace to a new root; a rule whose renamed
namespace is nested under a namespace that stays (`outer`) has no input form.
Slip refuses every spelling `projection_rule_not_simple` (its own code, no
Kiln call).

Request: an in-place split whose renamed namespace is a nested one (the
openings of `outer::legacy` renamed `acme` inside `outer`), with the same
queries.

The breadth plan's `rename-sys` shape (`llvm::sys` to `llvm::<new>`) is this
same rule shape and needs the same input.
