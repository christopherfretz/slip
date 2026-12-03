namespace legacy { int s() { return 1; } }
namespace acme { int t() { return 2; } }
int u() { return legacy::s() + acme::t(); }
