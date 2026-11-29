09 §6.2 R9 (review 1 `s08`): a dependent name that needs no edit is kept
whatever its found set; an ADL-only call in a requires-expression or template body
with an empty found set at definition is not refused when everything moves together.
Pre-image: `W`, `Printable`, and `show` all move together from `legacy` to `acme`.
Post-image: `namespace acme { ... }`, `print(t)` untouched, `static_assert` holds.
(No `refuse(dependent)` interim variant: `print(t)` needs no edit even in M4-R1a.)
