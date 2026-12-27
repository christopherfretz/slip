#include "dep/dep.h"
#include "f0.h"
namespace legacy { struct W { using type = decltype(C0()); };
int g() { return W::type{} + 1; }
int h() { W::type t = 2; return t; } }
int b() { return legacy::g() + legacy::h(); }
