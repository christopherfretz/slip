namespace legacy { int g() { return 1; } }
namespace acme { int y() { return 2; } }
int u() { return legacy::g() + acme::y(); }
