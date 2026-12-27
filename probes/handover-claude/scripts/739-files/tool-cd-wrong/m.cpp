#include "dep/dep.h"
namespace legacy { constexpr int k(Y, int) { return 7; }
int g() {
  char a[([](auto x) {
    if constexpr (requires { k({}, x); }) return 7; else return 50;
  }(0))];
  return sizeof a;
} }
int main() { return legacy::g(); }
