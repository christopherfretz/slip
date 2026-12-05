#pragma clang attribute push([[gnu::error("boom")]], apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
