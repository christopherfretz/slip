#include "dep.h"
template <class T, decltype(mk(T{})) *P = nullptr> int np() { return 0; }
namespace legacy {
enum E { e0 };
int u = np<E>();
}
