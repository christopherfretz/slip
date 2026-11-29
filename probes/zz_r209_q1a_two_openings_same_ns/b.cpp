namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(); }; }
namespace acme { int C::f() { return 1; } }
