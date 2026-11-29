09 §5.1 M5, §6.2 R3: an out-of-line definition or redeclaration at another scope
has its declarator qualifier respelled by R3; nothing is wrapped.
Pre-image: `legacy::C` is declared inside `namespace legacy`; `legacy::C::f()`
and `legacy::C::Inner` are defined out of line at global scope.
Post-image: `C` moves to `acme` (M1), and both out-of-line qualifiers are
respelled to `acme::C::`. Wrong edit: leaving `legacy::C::f()` fails to compile
because `legacy::C` no longer exists.
