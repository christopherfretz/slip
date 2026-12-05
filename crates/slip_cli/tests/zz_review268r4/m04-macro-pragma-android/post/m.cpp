#define PUSH _Pragma("clang attribute push(__attribute__((availability(android, unavailable))), apply_to = function)")
#define POP _Pragma("clang attribute pop")
PUSH
namespace acme { int a() { return 1; } }
POP
int u() { return acme::a(); }
