09 §8: an owned `extern "C"` function inside the rule root keeps its C-linkage
key and moves with its block for lookup (unless declared in a read-only or
rebuilt file, S1).
Pre-image: `extern "C" int c_entry()` inside `namespace legacy`, called via
`c_entry()` inside the block and `legacy::c_entry()` outside.
Post-image: the block moves to `acme`; `c_entry()` inside is kept (R2(b)), and
`legacy::c_entry` outside becomes `acme::c_entry` (R3). Wrong edit: leaving
`legacy::c_entry` fails to compile.
