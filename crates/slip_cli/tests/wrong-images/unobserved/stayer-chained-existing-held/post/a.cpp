namespace acme { int g() { return 1; } struct S { int v; }; int y(S s) { return s.v; } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::y(acme::S{2}) + modern::z(); }
