#include "dep/dep.h"
namespace legacy {
template <class T> struct Q {
struct K : Base {};
int g(K *k) { return k->AL::m(); }
};
template <> struct Q<int>::K : Base, OB, Rd {};
}
int main() {
using Q = legacy::Q<int>;
Q::K k;
return Q{}.g(&k);
}
