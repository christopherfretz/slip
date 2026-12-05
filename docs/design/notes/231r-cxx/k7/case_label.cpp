#include "../head.h"
template <class T> int f(T, int x) { switch (x) { case sizeof(void_t<typename T::Nope> *): return 1; } return 0; }
int u = f(n::S{}, 1);
