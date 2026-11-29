#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
}
static_assert(dep::call(legacy::Mine{7}) == 7);
