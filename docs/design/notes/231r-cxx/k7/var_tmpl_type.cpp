#include "../head.h"
template <class T> void_t<typename T::Nope> *v = nullptr;
void *u = v<n::S>;
