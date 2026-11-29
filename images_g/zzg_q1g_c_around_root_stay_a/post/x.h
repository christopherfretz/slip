#include "lopen.h"
namespace acme {

} namespace legacy { 
struct A { int v; };
} namespace acme { 

struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
#include "lclose.h"
