#include "side.h"
// WP-106 item 1 (§4.2 rule 2): void_t<decltype(h(T()))> records h's found set via own_spelling rule 4.
template <class T> using void_t = void;
#ifdef B
int h(int); long h(long); template <class T> void f(void_t<decltype(h(T()))>*);
#else
int h(int); template <class T> void f(void_t<decltype(h(T()))>*);
#endif
