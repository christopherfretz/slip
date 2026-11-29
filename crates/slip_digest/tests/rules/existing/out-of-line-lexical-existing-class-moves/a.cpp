namespace acme { int x() { return 0; } }
namespace legacy { int y() { return 0; } struct C { int f(); }; int C::f() { return 1; } }
