#include "../head.h"
template <class T, int N = sizeof(void_t<typename T::Nope> *)> struct DN {};
DN<n::S> x;
