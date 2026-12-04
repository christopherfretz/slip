#define PUSH_H _Pragma("GCC visibility push(hidden)")
#define POP _Pragma("GCC visibility pop")
namespace acme { int f() { return 1; } }
int u() { return acme::f(); }
