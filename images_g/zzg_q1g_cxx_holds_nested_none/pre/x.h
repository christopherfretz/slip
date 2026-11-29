namespace legacy {
struct A { int v; };
#include "lopen.h"
namespace v2 {
struct Y { int v; };
int w();
}
#include "lclose.h"
struct Z { int v; };
}
