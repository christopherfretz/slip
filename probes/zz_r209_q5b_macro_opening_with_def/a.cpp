#define DEFINE_F(ns) namespace ns { int C::f() { return 1; } }
namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(); }; }
DEFINE_F(legacy)
