09 §5.1 M1: an owned namespace block with no stayer in any observer has its
root name token (`legacy`) replaced by `acme`; nested openings inside it need
no edit.
Pre-image: `namespace legacy` with nested `namespace sub` declaring movers.
Post-image: only `legacy` in the opening header is renamed to `acme`, and
external references are respelled by R3. Wrong edit: leaving the block named
`legacy` breaks `static_assert(acme::sub::f() == 1)`.
