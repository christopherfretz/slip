09 §7 U4, §4 S4: a hidden friend (no declaration at namespace scope) moves
with its enclosing class untouched, and ADL still finds it through the moved class.
Pre-image: owned `legacy::Box` with hidden friend `peek(Box)` reading private
`secret == 6`; global `peek(legacy::Box{})`.
Post-image: `Box` moves to `acme::Box`, hidden friend untouched, `peek` found by
ADL. Wrong edit: qualifying the friend declaration is ill-formed.
