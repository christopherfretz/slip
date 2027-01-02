#pragma once
namespace legacy {
struct Item { int v = 1; };
struct A {
#include "line.inc"
};
struct B {
#include "line.inc"
};
struct C {
  struct Item { int v = 7; };
#include "line.inc"
};
}
