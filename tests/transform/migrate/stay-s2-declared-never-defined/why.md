09 §4 S2, §5.1 M4, §6.2 R4: a function or variable with external linkage
declared in owned code and defined in no observer stays in the old root.
Pre-image: `external_sym` and `external_var` have no definition in any observer;
`owned_fn` is defined and references both.
Post-image: `external_sym` and `external_var` stay as a run of two at the start
of `namespace legacy` (M4); `owned_fn` moves to `acme` and qualifies both with
`legacy::`. Wrong edit: moving `external_sym` breaks `&legacy::external_sym`.
