03 §7 hazard 2, 09 §6.2 R3: a qualified use `legacy::x::T` of a moved entity
must have its qualifier respelled to `acme::x::T`.
Pre-image: owned `legacy::x::T { int v; }`; global `use()` takes `legacy::x::T`.
Post-image: `legacy::x::T` becomes `acme::x::T` (R3).
Wrong edit: leaving `legacy::x::T` fails to compile.
