#include "cfg.h"
#ifdef V2
#define DECL struct Y { int v; };
#else
#define DECL
#endif
namespace acme {

} namespace legacy { 
struct S { int v; };
} namespace acme { 

NS_OPEN
DECL
NS_CLOSE

} namespace legacy { 
struct T { int v; };
} namespace acme { 

}
