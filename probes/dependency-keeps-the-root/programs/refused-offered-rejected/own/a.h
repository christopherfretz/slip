#pragma once
#include "d.h"
namespace legacy {
struct Info {
  int v;
};
namespace X86 {
enum Feature { F_A, F_B, F_MAX = 40 };
}
namespace sys {
Ref host();
namespace detail { namespace x86 { enum class Vendor { U, I }; Vendor vendor(int *); } }
}
}
