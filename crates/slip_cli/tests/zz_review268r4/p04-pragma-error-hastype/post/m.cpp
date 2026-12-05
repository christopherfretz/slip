#pragma clang attribute push(__attribute__((error("boom"))), apply_to = hasType(functionType))
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
