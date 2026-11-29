#include <cstdio>
namespace n { struct X {}; inline int g(X) { return 1; } }
struct B {
  template <class T> static int g(T) { return 2; }
  template <class T> int call(T t) { return g(t); }
};
int main() { printf("clang: B{}.call(n::X{}) -> %d (2 = B::g, 1 = n::g)\n", B{}.call(n::X{})); }
