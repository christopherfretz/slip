#include "dep/acme_inline.h"
struct S {
  static constexpr int v = 1;
};
namespace legacy {
constexpr int g() { return S::v; }
static_assert(g() == 1);
}
