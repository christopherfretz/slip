#include "cfg.h"
namespace acme {
#ifdef V2
namespace v2 {
#endif
struct Y { int v; };
#ifdef V2
}

} namespace legacy { 
int only2();
} namespace acme { 

#endif
}
