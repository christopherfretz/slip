namespace acme {
#ifdef V2
#include "inner.h"
#else
struct Y { int v; };
#endif

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
