namespace legacy {
#include "open.h"
struct Y { int v; };
#include "close.h"
}
namespace acme {

} namespace legacy { 
struct A { int v; };
} namespace acme { 

struct B { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
