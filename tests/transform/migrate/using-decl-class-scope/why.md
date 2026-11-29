09 §7 U2, §6.2 R3: a using-declaration at class scope (`using legacy::Base::f;`)
is respelled by R3 on its qualifier when `Base` moves.
Pre-image: owned `legacy::Base` with `f(int)`; global `Derived : legacy::Base`
writes `using legacy::Base::f;` and overloads `f(double)`.
Post-image: `Base` moves to `acme::Base`, base specifier and class-scope
using-declaration both become `acme::Base`. Wrong edit: leaving `legacy::Base::f`
fails to compile.
