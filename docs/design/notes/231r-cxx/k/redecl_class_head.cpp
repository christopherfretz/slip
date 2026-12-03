#include "../head.h"
template <class T, class = void_t<typename T::X>> struct RD;
template <class T, class> struct RD {};
RD<n::S> x;
