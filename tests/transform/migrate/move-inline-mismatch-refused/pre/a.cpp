#include "dep/acme_inline.h"
namespace legacy {
namespace v1 {
struct S {
  static constexpr int v = 1;
};
}
}
static_assert(legacy::v1::S::v == 1);
