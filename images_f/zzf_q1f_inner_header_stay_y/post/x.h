namespace acme {
#ifdef V2
#include "inner.h"
#else

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

#endif
struct Z { int v; };
}
