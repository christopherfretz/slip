#include "../head.h"
template <class T, class = void_t<typename T::Nope>> struct CD {};
CD<n::S> x;
