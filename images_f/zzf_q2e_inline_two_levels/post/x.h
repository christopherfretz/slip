#include "cfg.h"
namespace acme {

} namespace legacy { 
struct S { int v; };
} namespace acme { 

#ifdef V2
inline namespace a { inline namespace b {
#endif
struct Y { int v; };
#ifdef V2
} }
#endif

} namespace legacy { 
struct T { int v; };
} namespace acme { 

}
