#include "lopen.h"
namespace acme {
struct A { int v; };
struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
#include "lclose.h"
