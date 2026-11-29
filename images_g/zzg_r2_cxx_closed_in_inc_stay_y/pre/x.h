namespace legacy {
struct A { int v; };
extern "C++" {
struct Y { int v; };
#include "l.inc"
struct Z { int v; };
}
