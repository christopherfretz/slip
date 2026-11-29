09 §6.2 R9 (review 1 `s08_concept_requires`): a dependent name that needs no
edit is kept regardless of having an empty found set at definition.
Pre-image: `W` with hidden friend `print`, concept `Printable` with requires-expr
`print(t)` (empty found set, ADL-only), and `show(t)` all in `namespace legacy`.
Post-image: entire block moves to `namespace acme`, `print(t)` untouched,
`static_assert(show(W{3}) == 3)` holds. Wrong edit: refusing empty found set.
