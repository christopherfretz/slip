namespace acme {

} namespace legacy { 
struct A { int v; };
} namespace acme { 

#include "lopen.h"
struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

#include "lclose.h"
struct Z { int v; };
}
