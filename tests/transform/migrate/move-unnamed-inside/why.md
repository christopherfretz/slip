09 §5.1 M1, §8: an unnamed namespace nested inside the rule root moves with its
enclosing block; internal references to its members stay unqualified (R2(b)).
Pre-image: `namespace legacy { namespace { helper(); } use(); }`.
Post-image: `namespace legacy` is renamed to `namespace acme`; `namespace { ... }`
and `helper()` are untouched. Wrong edit: qualifying `helper()` with the old
root fails to compile.
