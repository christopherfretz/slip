// the mover's `f` kept: ill-formed.
namespace legacy { int f(); }                       // DEP
int legacy::f() { return 1; }
int u() { return legacy::f(); }
namespace acme { inline int g() { return f(); } }
int main() { return u() + acme::g(); }
