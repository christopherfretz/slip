#define DECL(n) E_##n,
namespace dep_ns {
enum DepE {
#include "funcs.def"
};
}
