#include "dep/dep.h"
namespace legacy { struct V { using type = TYPE(); };
int first() { return V::type{}.v; }
struct W { using type = TYPE(); };
int g() { return W::type{}.v; }
int h() { W::type t; return t.get(); }
int unrelated() { return 2; } }
int main() { return legacy::first() + legacy::g() + legacy::h() + legacy::unrelated(); }
