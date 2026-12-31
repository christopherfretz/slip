#include "dep/dep.h"
namespace legacy { extern "C" int cf(int x, int y) { return x + y; } }
// apart
namespace app { template <class T> int f(T t) { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }
int main() { return app::f(1); }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
