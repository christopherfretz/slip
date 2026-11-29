#include "m_use.h"
#include "dep/k.h"
namespace M {
constexpr int h() {
  Foo f{1};
  return f.a + use_mover();
}
}
static_assert(M::h() == 11);
static_assert(k() == 2);
