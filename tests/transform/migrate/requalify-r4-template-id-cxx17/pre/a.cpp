#include "dep/dep.h"
namespace legacy {
struct S {
  int a;
};
constexpr bool check(int v) { return isa<S>(v); }
}
static_assert(legacy::check(sizeof(legacy::S)));
