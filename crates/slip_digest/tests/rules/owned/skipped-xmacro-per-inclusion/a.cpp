#include "dep.h"
namespace legacy {
#include "funcs.def"
}
void use() { dep_ns::inc_fn(); legacy::inc_fn(); }
