#include "../head.h"
template <class T, class = void_t<typename T::X>> struct CD {};
CD<n::S> x;
