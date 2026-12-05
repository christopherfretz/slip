#define AV availability(android, unavailable)
_Pragma("clang attribute push(__attribute__((AV)), apply_to = function)")
namespace acme { int a() { return 1; } }
_Pragma("clang attribute pop")
int u() { return acme::a(); }
