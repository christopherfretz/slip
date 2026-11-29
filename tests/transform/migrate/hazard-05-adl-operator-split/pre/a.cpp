#include "dep/dep.h"
namespace legacy {
struct Val {
  int v;
};
}
static_assert(legacy::Val{3} == legacy::Val{3});
