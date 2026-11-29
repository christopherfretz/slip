#define QUAL(ns) ns::C::
namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(); }; }
int QUAL(acme) f() { return 1; }
