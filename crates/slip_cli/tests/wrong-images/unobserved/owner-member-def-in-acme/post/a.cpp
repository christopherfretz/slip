namespace legacy { struct C { static int g(); }; }
namespace acme { int legacy::C::g() { return 1; } int m() { return 2; } }
int u() { return legacy::C::g() + acme::m(); }
