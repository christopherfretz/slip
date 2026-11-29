#define OPEN(ns) namespace ns {
#define CLOSE }
namespace acme { int x() { return 0; } }
OPEN(legacy) namespace d { struct C { int f(); }; } int d::C::f() { return 1; } CLOSE
