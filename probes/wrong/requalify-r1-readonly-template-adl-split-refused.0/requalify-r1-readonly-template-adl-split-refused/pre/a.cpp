#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
};
}
static_assert(dep::call(acme::Mine{7}) == 7);
