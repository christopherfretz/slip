#include "dep/dep.h"
namespace acme {
struct Val {
  int v;
};
}
static_assert(acme::Val{3} == acme::Val{3});
