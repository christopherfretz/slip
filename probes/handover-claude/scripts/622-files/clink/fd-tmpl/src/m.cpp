#include "dep/dep.h"
extern "C" constexpr int c(int v) { return v; }
namespace legacy { template <class T, int V = c(T{7})> int p(int) { return 1; }
  template <class T> int p(...) { return 2; } int g() { return p<int>(0); } }
int main() { return legacy::g(); }
