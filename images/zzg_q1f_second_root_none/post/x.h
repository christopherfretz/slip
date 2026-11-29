namespace legacy {
#include "open.h"
struct Y { int v; };
#include "close.h"
}
namespace acme {
struct A { int v; };
struct B { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
