namespace acme { template <class T> inline auto g() { extern int k __asm__("hook"); return 0; }
template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }
namespace legacy { struct S {}; inline int f(S, int) { return 7; }
template <class T> int h(T t) { return f(t, 0); } }
namespace legacy { inline int e() { return f(S(), 0); } }
namespace acme { int k = 50; }
int late() { return acme::g<legacy::S>(); }
extern "C" __attribute__((weak)) int hook;
int main() { legacy::e(); late(); return &hook ? hook : 7; }
