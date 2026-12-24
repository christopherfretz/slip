#include "d.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> constexpr int g(T x) {
  if constexpr (requires { k({1}, x); }) return 7; else return 50;
}
}
int main() { return legacy::g(0); }
