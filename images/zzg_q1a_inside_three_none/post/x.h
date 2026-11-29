namespace legacy {
struct B { int v; };
#include "open.h"
#include "mid.h"
struct Y { int v; };
int w();
#include "close.h"
struct Z { int v; };
}
