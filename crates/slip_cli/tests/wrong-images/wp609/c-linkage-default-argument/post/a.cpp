#include "dep/dep.h"
namespace acme { extern "C" int cf(int x, int y) { return x + y; } }
namespace app {
template <class T> int f(T t) {
  if constexpr (requires { acme::cf(t); }) return 3; else return 4;
}
}
int main() { return app::f(1); }
