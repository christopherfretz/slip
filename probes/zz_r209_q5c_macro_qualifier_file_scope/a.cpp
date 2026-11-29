#define QUAL(ns) ns::C::
namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
int QUAL(legacy) f() { return 1; }
