namespace acme {
struct A { int v; };
#include "lopen.h"
struct Y { int v; };

} namespace legacy { 
struct Q { int v; };
} namespace acme { 

#include "lclose.h"
struct Z { int v; };
}
