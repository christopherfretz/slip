namespace acme {
struct A { int v; };
#include "lopen.h"
struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

#include "lclose.h"

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
