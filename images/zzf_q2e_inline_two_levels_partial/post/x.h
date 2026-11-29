#include "cfg.h"
namespace acme {

} namespace legacy { 
struct S { int v; };
} namespace acme { 

inline namespace a {
#ifdef V2
inline namespace b {
#endif
struct Y { int v; };
#ifdef V2
}
#endif
}

} namespace legacy { 
struct T { int v; };
} namespace acme { 

}
