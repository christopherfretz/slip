#define DECL(n) #n,
namespace dep_ns {
inline const char* names[] = {
#include "funcs.def"
};
}
