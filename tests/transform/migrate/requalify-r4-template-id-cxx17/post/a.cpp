#include "dep/dep.h"
namespace acme {
struct S {
  int a;
};
constexpr bool check(int v) { return legacy::isa<S>(v); }
}
static_assert(acme::check(sizeof(acme::S)));
