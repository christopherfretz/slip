namespace legacy { int g() { return 1; } }
namespace acme { struct S { int v; }; int y(S s) { return s.v; } int z() { return 3; } }
int u() { return legacy::g() + acme::y(acme::S{2}) + acme::z(); }
