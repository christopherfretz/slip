// errors: yes
// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: another concept, the friend through `#include`.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class U> requires C<U> class X;
struct S {
#include "fr.h"
};
}
