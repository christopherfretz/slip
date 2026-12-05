#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = hasType(functionType))
namespace acme { int a() { return 1; } }
#pragma clang attribute pop
int u() { return acme::a(); }
