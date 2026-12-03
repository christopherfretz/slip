#include "../head.h"
template <class T> int v = sizeof(void_t<typename T::Nope> *);
int u = v<n::S>;
