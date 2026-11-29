// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

namespace N {
template<class U> requires C<U> class X;
struct S1 {
#include "fr.h"
};
struct S2 {
#include "fr.h"
};
}
