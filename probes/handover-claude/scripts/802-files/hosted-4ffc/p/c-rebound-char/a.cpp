#include "dep/dep.h"
namespace legacy {
template <class T> struct Q {
struct K : Base {};
int g(K *k) { return k->AL::m(); }
};
template <> struct Q<int>::K : Base, OB, Rd {};
}
int main() {
using Q = legacy::Q<char>;
Q::K k;
return Q{}.g(&k);
}
