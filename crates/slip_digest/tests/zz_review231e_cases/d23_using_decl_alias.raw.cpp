// std: c++20
#include "head.h"
namespace q { template <class T, class U = void_t<typename T::X>> using AD = int;
 }
namespace m { using q::AD; }
m::AD<n::S> v = 0;
