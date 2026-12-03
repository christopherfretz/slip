#pragma clang attribute push(__attribute__((visibility("hidden"))), apply_to = namespace)
namespace n { int f() { return 1; } }
#pragma clang attribute pop
