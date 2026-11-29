// std: c++20
#include "side.h"
// WP-126 FR3 variant (found, not fixed): requalifying a friend function template inside a
// class template differs in the friend's own unit (pitfall N25 holds only in a
// class that is no template). Not a name of the head: see the `# needs` line.
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
S<int> s;
}
