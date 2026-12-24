#include "1-operator-moves/dep/o.h"
namespace legacy {
template <class T> struct Rf { static int of(T t) { int s=0; for (int x : t) s+=x; return s; } };
template <class T> struct Ex { static int of(T t) { int s=0; for (auto b=t.begin(), e=t.end(); b!=e; ++b) s+=*b; return s; } };
inline bool operator!=(other::It a, other::It b) { return a.p != b.p; }
}
#include <cstdio>
int main(){ printf("range-for %d written-out %d\n", legacy::Rf<other::R>::of({}), legacy::Ex<other::R>::of({})); }
