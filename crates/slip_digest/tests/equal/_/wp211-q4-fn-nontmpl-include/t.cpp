// std: c++20
#include "side.h"
// WP-211 (Q4 variant): non-template friend fn in class template through an #include.
namespace N {
int g(int);
template<class V> struct S {
#include "fr.h"
};
}
