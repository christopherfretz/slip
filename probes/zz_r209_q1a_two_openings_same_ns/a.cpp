namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
namespace legacy { int C::f() { return 1; } }
