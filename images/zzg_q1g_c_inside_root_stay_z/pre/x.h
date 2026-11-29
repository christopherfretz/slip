namespace legacy {
struct A { int v; };
#include "lopen.h"
struct Y { int v; };
int w();
#include "lclose.h"
struct Z { int v; };
}
