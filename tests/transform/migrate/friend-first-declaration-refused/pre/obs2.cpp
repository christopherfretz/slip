#include "dep/dep.h"
#include "box.h"
namespace legacy {
constexpr int probe(int x) { return Box::secret + x; }
}
static_assert(legacy::probe(0) == 4);
