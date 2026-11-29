namespace legacy {
namespace detail {
struct A { int v; };
#include "open.h"
struct Y { int v; };
int w();
#include "close.h"
}
struct Z { int v; };
struct T { int v; };
}
