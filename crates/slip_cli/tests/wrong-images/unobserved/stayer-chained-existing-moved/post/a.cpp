namespace acme { int g() { return 1; } struct S { int v; }; }
namespace modern { int y(acme::S s) { return s.v; } int z() { return 3; } }
int u() { return acme::g() + modern::y(acme::S{2}) + modern::z(); }
