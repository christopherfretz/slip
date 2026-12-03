namespace n __attribute__((visibility("hidden"))) { extern "C" int cf() { return 1; } typedef struct { void f(); } T; }
void n::T::f() {}
namespace n { struct P { int a, b; }; auto [p, q] = P{}; }
namespace n __attribute__((visibility("hidden"))) { auto [r, t] = P{}; inline int iv = 3; int *use() { return &iv; } }
