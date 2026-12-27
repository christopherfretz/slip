#include "dep/dep.h"
namespace legacy {
struct H : OB { };
template <class T> int f(T) {
struct L : T, legacy::B {} l;
return l.AL::m();
}
}
int main() { return legacy::f(legacy::H{}); }
