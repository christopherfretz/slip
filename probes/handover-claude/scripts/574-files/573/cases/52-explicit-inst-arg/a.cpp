#include "dep/dep.h"
namespace legacy { template <int N> struct Q { static constexpr int v = N; }; template struct Q<[](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))>; }
int main() { return legacy::Q<4>::v; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
