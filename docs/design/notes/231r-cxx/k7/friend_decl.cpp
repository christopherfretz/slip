#include "../head.h"
template <class T> struct W { friend int fr(W, void_t<typename T::Nope> * = nullptr) { return 0; } };
int u = fr(W<n::S>{});
