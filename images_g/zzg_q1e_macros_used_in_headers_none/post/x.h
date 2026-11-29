namespace legacy {
struct A { int v; };
#include "open.h"
struct Y { int v; };
int w();
#include "close.h"
struct Z { int v; };
}
