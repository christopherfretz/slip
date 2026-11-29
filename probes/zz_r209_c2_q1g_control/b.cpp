int y() { return 1; }
namespace acme { int y() { return 2; } struct C { int f(); }; int C::f() { return 0; } }
