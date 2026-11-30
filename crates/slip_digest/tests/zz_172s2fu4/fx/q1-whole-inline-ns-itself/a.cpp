namespace legacy { int g() { return 1; } }
namespace acme { int z() { return 3; } inline namespace v1 { int y() { return 2; } } }
int u() { return legacy::g() + acme::z() + acme::y(); }
