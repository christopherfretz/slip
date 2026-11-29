namespace legacy {
namespace v2 { struct Y; }
struct B { int v; };
#include "open.h"
struct Y { int v; };
struct M { int v; };
#include "close.h"
}
