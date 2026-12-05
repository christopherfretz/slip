#pragma clang attribute push(__attribute__((weak)), apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
