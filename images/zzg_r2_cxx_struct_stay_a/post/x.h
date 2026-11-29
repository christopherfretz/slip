namespace acme {

} namespace legacy { 
struct A { int v; };
} namespace acme { 

#include "lopen.h"
struct Y { int v; };
struct Q { int v; };
#include "lclose.h"
struct Z { int v; };
}
