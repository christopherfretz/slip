int y() { return 1; }
namespace acme { struct C { int f(); }; int C::f() { return 0; } }
namespace legacy { int y() { return 2; } }
