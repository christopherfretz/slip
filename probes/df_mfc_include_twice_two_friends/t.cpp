// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#define NM X
#define CC K
#include "fr.h"
#undef NM
#undef CC
#define NM Y
#ifdef B
#define CC L
#else
#define CC K
#endif
#include "fr.h"
};
}
