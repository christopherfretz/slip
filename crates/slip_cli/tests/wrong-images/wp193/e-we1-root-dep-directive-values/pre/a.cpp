#include "dep/o.h"
namespace legacy {
constexpr int g() { return 2; }
}
constexpr int v() { return ::acme::g(); }
constexpr bool zz_check_0 = v() == 1;
