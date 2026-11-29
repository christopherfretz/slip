namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
int legacy::C::f() { return 1; }
