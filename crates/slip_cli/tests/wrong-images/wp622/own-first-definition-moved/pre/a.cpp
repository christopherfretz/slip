#include "own.h"
#include "dep/dep.h"
namespace legacy { extern "C" constexpr int hv(int a) { return a; } }
template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template <class T> int pick(...) { return 2; }
namespace legacy { int o() { return pick<int>(0); } }
int main() { return legacy::o(); }
