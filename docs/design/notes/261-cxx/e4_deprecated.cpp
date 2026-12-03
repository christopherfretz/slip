// [[deprecated]] on a namespace: diagnostics only; clang 19 warns at a use iff the
// LATEST opening before the use carries the attribute (no merging across openings).
namespace [[deprecated("first")]] n { int a; }
int u1 = n::a;                      // warns: latest opening is deprecated
namespace n { int b; }
int u2 = n::a;                      // no warning: the latest opening is plain
namespace n __attribute__((deprecated("gnu"))) { int c; }
int u3 = n::b;                      // warns
using namespace n;                  // warns
namespace m = n;                    // warns
int u4 = a;                         // no warning: the namespace is not named
namespace n { inline namespace [[deprecated]] v {int d;} }
int u5 = n::d;                      // no warning: v is not named
int u6 = n::v::d;                   // warns (v)
