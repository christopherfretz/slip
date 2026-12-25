// std: c++26
#include "side.h"
// §10.8: a reflection of a function or variable with C language linkage that
// two namespaces declare. Kiln has one entity and one reflection for both, g++
// 16.1 a reflection of each. With one namespace, also through a redeclaration,
// a friend or a block-scope declaration in it, the reflection is written. A
// member of a class has C++ language linkage in an `extern "C"` block too, and
// an internal variable has none.
template <auto V> constexpr int q = 0;
template <auto V> struct Key;
extern "C" {
void function();
extern int variable;
void once();
void once();
extern int block;
static int internal;
struct S { void m(); static int s; friend void once(); };
int in_block() { extern int block; return block; }
}
namespace n {
extern "C" {
void function();
extern int variable;
void alone();
}
int of_alone() { return q<^^alone>; }
}
int name() { return q<^^function>; }
int other_name() { return q<^^n::function>; }
int object() { return q<^^variable>; }
int equal() { constexpr bool same = ^^function == ^^n::function; return same; }
struct Class { static constexpr int v = q<^^function>; };
template <class T> int dependent() { return sizeof(T) + q<^^function>; }
int instantiated() { return dependent<int>(); }
Key<^^function>* key;
int of_once() { return q<^^once> + q<^^block>; }
int of_member() { return q<^^S::m> + q<^^S::s> + q<^^internal>; }
