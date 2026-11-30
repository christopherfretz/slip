#include "side.h"
// WP-214: paren vs brace on a member whose class has an initializer-list constructor: `v(3, 1)` picks V(int, int), `v{3, 1}` V(initializer_list<int>) when instantiated.
namespace std { template<class E> class initializer_list { const E *b; decltype(sizeof 0) n; public: initializer_list(); }; }
struct V { V(int, int); V(std::initializer_list<int>); };
#ifdef B
template<class T> struct S { V v; S() : v{3, 1} {} };
#else
template<class T> struct S { V v; S() : v(3, 1) {} };
#endif
