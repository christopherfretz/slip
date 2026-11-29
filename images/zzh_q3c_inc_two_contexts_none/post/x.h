namespace acme {
struct S { int v; };

} namespace legacy { 
#include "v.h"
} namespace acme { 

struct M { int v; };
}
