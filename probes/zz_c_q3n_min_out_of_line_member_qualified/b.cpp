namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(); }; }
int acme::C::f() { return 1; }
