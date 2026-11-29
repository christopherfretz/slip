// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

#ifdef B
#define FRM template<int v> requires (v > K) friend struct N::Y; static_assert(K > 0);
#else
#define FRM template<int v> requires (v > K) friend struct Y; static_assert(K > 0);
#endif
namespace N {
constexpr int K = 3;
template<int v> requires (v > K) struct Y;
struct S { FRM };
}
