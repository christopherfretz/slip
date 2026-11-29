#define OPEN(ns) namespace ns {
#define CLOSE }
namespace acme { int x() { return 0; } }
OPEN(acme) struct C { int f(); }; int C::f() { return 1; } CLOSE
