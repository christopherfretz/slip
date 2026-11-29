#include "cfg.h"
namespace acme {

} namespace legacy { 
struct S { int v; };
} namespace acme { 

NS_OPEN
#ifdef V2
struct Y { int v; };
#endif
NS_CLOSE

} namespace legacy { 
struct T { int v; };
} namespace acme { 

}
