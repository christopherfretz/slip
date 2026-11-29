namespace acme { int x() { return 0; } }
namespace acme { namespace v2 { struct C { int f(); }; int C::f() { return 1; } } }
