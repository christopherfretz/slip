#pragma clang attribute push(__attribute__((objc_root_class)), apply_to = namespace)
namespace acme { int a() { return 1; } }
#pragma clang attribute pop
int u() { return acme::a(); }
