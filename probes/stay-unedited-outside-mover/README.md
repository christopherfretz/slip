# Unedited site outside any moving declaration under the stay rule

Minimal two-file program (`h.h` + `m.cpp`) where an unedited `spell_rejected`
site (`legacy::operator+(a, b)`) sits in `main()` in `m.cpp`, outside any
moving declaration while `h.h` holds both `legacy::C` and `legacy::operator+`.

Under the stay rule, a diagnostic blamed on an unedited site records no unit
in `blame.units`, and `blame.around` only records moving declarations lexically
enclosing the diagnostic caret (`survey.enclosing`). When both are empty and
the rejected reader's own file (`m.cpp`) defines no movers, `whole_files`
falls back to holding every mover of every file the reader reads (`inputs`),
so every mover in `h.h` (`legacy::C` as well as `legacy::operator+`) stays
rather than only the operator.
