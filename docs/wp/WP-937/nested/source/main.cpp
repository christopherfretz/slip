#include "../../dep/lib.h"
struct W { int v;
  template <class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {}
  template <class U> constexpr W(U, long) : v(1) {} };
constexpr int take(W) { return 1; }
template <class T> concept C = requires { requires take({T(), 0}) > 0; };
template <class T> requires C<T> constexpr int S() { return 1; }
namespace legacy { template <class T> constexpr int pick(unsigned, T) { return 2; } }
static_assert(S<acme::X>() == 1);
int main() { return 0; }
