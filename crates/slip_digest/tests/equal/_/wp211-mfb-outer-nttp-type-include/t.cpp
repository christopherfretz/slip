// std: c++20
#include "side.h"
// WP-211 (MF-B variant): outer-param NTTP type through an #include, instantiated.
namespace N {
template<int v> struct Y;
template<class V> struct S {
#include "fr.h"
};
S<int> s;
}
