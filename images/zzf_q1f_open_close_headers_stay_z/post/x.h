namespace acme {
#ifdef V2
#include "open.h"
#endif
struct Y { int v; };
#ifdef V2
#include "close.h"
#endif

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
