#include "side.h"
// WP-609: a function that only the instantiation of a class defines, by a
// friend declaration, and that something outside every such class declares.
// A call of it is the same in an image that does not instantiate the class
// and links to nothing, or to another definition.
int hook(int);
struct Key { friend int tagged(Key); };
template <class U> int many(U);
template <class T> struct Set {
    friend int hook(int) { return 1; }
    friend int tagged(Key) { return 2; }
    template <class U> friend int many(U) { return 3; }
};
#ifndef B
Set<int> s;
#endif
int use() { return hook(0) + tagged(Key()) + many(0); }
