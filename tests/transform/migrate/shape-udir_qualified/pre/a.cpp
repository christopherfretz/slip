#include "use.h"
constexpr int h() {
  ::Foo f{1};
  return f.a + use_mover();
}
static_assert(h() == 11);
