namespace acme { int x() { return 0; } }
namespace legacy { int y() { return 0; } }
namespace acme { struct C { int f(); }; int C::f() { return 1; } }
