#include "dep.h"
namespace acme {
#include "funcs.def"
}
void use() { dep_ns::inc_fn(); acme::inc_fn(); }
