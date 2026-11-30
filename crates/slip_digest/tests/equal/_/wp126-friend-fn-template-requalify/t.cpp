// std: c++20
#include "side.h"
// WP-126 FR1: requalifying a friend function template must stay equal
// (mirrors pitfall N25: unqualified has no FriendForm row, qualified has
// FriendFormKind::Function whose heads are already in the FunctionTemplate key).
namespace N {
template<class T> int peek(const T &);
struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
