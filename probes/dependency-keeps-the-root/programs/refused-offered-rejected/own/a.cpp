#include "a.h"
#include "kit.h"
using namespace legacy;
static int probe(int *f) { return f[0] + X86::F_B; }
namespace legacy {
namespace sys {
namespace detail {
namespace x86 {
Vendor vendor(int *m) { *m = 1; return Vendor::I; }
}
}
}
}
using namespace legacy::sys::detail::x86;
static void features(unsigned *f) { f[0] = X86::F_B; }
Ref sys::host() {
  int m = 0;
  const Vendor v = vendor(&m);
  if (v == Vendor::U)
    return 9;
  unsigned Features[(X86::F_MAX + 31) / 32] = {0};
  features(Features);
  return Features[0] + sizeof(Features) / sizeof(unsigned);
}
int main() { return legacy::sys::host().n + kit::show(legacy::Info{3}); }
