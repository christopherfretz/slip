namespace acme { namespace d { int x() { return 0; } } }
namespace legacy { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }
