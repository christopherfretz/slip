#include "side.h"
// WP-325: a destructor's written type reaches the profile-spelling walk
// through a friend's specialization argument.
struct D { ~D(); };
template <class T, auto I> struct It;
template <class T> struct M { friend struct It<T, sizeof(((D *)nullptr)->~D(), 0)>; };
int g() { return 0; }
