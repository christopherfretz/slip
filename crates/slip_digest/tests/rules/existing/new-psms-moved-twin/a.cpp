namespace legacy { int z() { return 1; } }
namespace acme { int y() { return 2; } int z() { return 3; } }
int u() { return legacy::z() + acme::y() + acme::z(); }
