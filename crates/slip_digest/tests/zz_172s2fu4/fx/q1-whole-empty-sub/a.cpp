namespace legacy { int g() { return 1; } }
namespace acme { int z() { return 3; } namespace sub { } }
int u() { return legacy::g() + acme::z(); }
