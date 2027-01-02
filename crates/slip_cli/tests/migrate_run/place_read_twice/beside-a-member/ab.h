#pragma once
namespace legacy {
inline int limit = 1;
struct A {
#include "line.inc"
};
struct B {
#include "line.inc"
};
struct C {
  int limit = 7;
#include "line.inc"
};
}
