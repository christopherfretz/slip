// side S: `legacy::f` keep; `f` from the mover: spell_s legacy.
namespace legacy { int f(); }                       // DEP
int legacy::f() { return 1; }
int u() { return legacy::f(); }
namespace acme { inline int g() { return legacy::f(); } }
int main() { return u() + acme::g(); }
