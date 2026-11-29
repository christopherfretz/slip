namespace acme {
struct A { int v; };
#include "lopen.h"

} namespace legacy { 
struct Y { int v; };
int w();
} namespace acme { 

#include "lclose.h"
struct Z { int v; };
}
