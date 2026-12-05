#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = record)
namespace acme { struct S { int x; }; }
#pragma clang attribute pop
int u() { acme::S s{1}; return s.x; }
