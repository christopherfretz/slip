#include <cstdio>
namespace n { struct X {}; template <class T> int g(X, int) { return 1; } }
struct B {
  template <class T> static int g(T, long) { return 2; }
  template <class T> int call(T t) { return g<T>(t, 0); }
};
int main() { printf("clang: %d (2 = B::g member, 1 = n::g by ADL)\n", B{}.call(n::X{})); }
