#include "dep/dep.h"
namespace legacy { template <int N> struct Q { static constexpr int v = N; }; template <int N> int t() { return N; } template <int N> int vt = N; }
// apart
namespace legacy { template int vt<DEPK()>; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
