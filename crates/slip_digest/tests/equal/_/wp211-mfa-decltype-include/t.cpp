// std: c++20
#include "side.h"
// WP-211 (MF-A variant): decltype(K) and Arr<K>* in friend head through an #include.
template<int> struct Arr;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Arr<K> *a> struct X;
struct S {
#include "fr.h"
};
}
