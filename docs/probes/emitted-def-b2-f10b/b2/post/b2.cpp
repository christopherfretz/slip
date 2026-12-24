namespace acme { template <class T> inline auto g() { extern int k __asm__("hook"); return 0; }
template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }
namespace acme { struct S {}; inline int f(S, int) { return 7; }
template <class T> int h(T t) { return f(t, 0); } }
namespace acme { inline int e() { return f(S(), 0); } }
namespace acme { int k = 50; }
int late() { return acme::g<acme::S>(); }
extern "C" __attribute__((weak)) int hook;
int main() { acme::e(); late(); return &hook ? hook : 7; }
