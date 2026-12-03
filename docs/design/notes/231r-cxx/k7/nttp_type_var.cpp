#include "../head.h"
template <class T, void_t<typename T::Nope> *P = nullptr> int v = 0;
int u = v<n::S>;
