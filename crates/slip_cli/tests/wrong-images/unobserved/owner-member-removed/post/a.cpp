namespace legacy { struct C { }; }
namespace acme { int g() { return 1; } int m() { return 2; } }
int u() { legacy::C c; (void)c; return acme::m(); }
