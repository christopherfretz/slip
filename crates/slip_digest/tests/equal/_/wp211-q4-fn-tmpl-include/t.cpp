// std: c++20
#include "side.h"
// WP-211 (Q4 variant): friend function template in class template through an #include.
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#include "fr.h"
};
S<int> s;
}
