namespace acme { int x() { return 0; } }
namespace acme { namespace v2 { struct C { int f(); }; } int v2::C::f() { return 1; } }
