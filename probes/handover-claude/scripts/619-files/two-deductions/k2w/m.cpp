#include "dep/dep.h"
namespace legacy {
template <class T> struct G { int m(); };
template <class T> int G<T>::m() { return 1; }
template <class T> requires (ok<T>) struct G<T> { int m(); };
template <class T> requires (ok<T>) int G<T>::m() { return 7; }
int g() { return G<int>().m(); }
}
int main() { return legacy::g(); }
