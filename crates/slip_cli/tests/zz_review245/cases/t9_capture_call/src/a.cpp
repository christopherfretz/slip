#include "dep/acme.h"
namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
namespace hub { using namespace ::ext; }
using namespace hub;
namespace legacy {
inline int f() { return h(1); }
inline int t() { E x; return x.e; }
}
int main() { return legacy::f() * 10 + legacy::t(); }
