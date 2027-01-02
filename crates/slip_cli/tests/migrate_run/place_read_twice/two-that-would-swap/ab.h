#pragma once
struct Info { int v = 1; };
namespace legacy {
struct Info { int v = 2; };
struct A {
#include "line.inc"
};
}
namespace neu {
struct B {
#include "line.inc"
};
}
