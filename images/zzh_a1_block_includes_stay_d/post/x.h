namespace acme {
struct A { int v; };

} namespace legacy { 
extern "C++" {
#include "v.h"
}
} namespace acme { 

struct Z { int v; };
}
