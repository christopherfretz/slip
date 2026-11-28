09 §6.2 R6a (ii), §11.3, §20 (WP-178 ruling 2): moving `legacy::sub::g()` into
`acme::sub` puts read-only non-function `acme::sub::describe` on its new chain,
turning off ADL; because `describe` is a hidden friend of `C` with no qualified
name, R6a refuses `adl_only` pinning `{ctx(p)}` (`legacy::sub::g()`).
Pre-image: owned `legacy::C` with hidden friend `describe(C) == c.v`; owned
`legacy::sub::g()` calling `describe(C{4})`; read-only `acme::sub::describe`.
Expected refusal: `refuse(adl_only)` at `a.cpp:8:28` pinning `legacy::sub::g()`.
Wrong edit: moving `g` to `acme::sub` invokes `acme::sub::describe` (`== 99`).
