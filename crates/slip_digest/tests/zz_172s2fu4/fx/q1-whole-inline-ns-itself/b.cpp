namespace acme { int g() { return 1; } inline namespace v1 { int y() { return 2; } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + modern::z() + acme::y(); }
