namespace legacy {
struct A { int v; };
namespace v2 {
struct Y { int v; };
#include "body.inc"
struct Z { int v; };
}
struct T { int v; };
}
