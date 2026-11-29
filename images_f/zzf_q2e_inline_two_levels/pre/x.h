#include "cfg.h"
namespace legacy {
struct S { int v; };
#ifdef V2
inline namespace a { inline namespace b {
#endif
struct Y { int v; };
#ifdef V2
} }
#endif
struct T { int v; };
}
