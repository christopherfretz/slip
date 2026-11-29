#define DECL(n) int n();
namespace dep_ns {
#include "funcs.def"
}
#undef DECL
