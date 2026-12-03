#include "../head.h"
template <class T, class = void_t<typename T::Nope>> struct W {};
W<n::S> w;
