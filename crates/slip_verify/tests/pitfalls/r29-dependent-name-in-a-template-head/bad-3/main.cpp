#include "dep.h"
template <class T, decltype(mk(T{})) *P = nullptr> int np() { return 0; }
namespace acme {
enum E { e0 };
int u = np<E>();
}
