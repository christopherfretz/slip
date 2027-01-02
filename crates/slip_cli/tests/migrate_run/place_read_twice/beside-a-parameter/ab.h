#pragma once
namespace legacy {
inline int limit = 1;
struct A {
#include "line.inc"
};
struct B {
#include "line.inc"
};
template <int limit>
struct C {
#include "line.inc"
};
}
