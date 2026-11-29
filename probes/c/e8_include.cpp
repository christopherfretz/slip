char f(int);
#ifdef B
long f(long);
#endif
template <class T> int g(T t) {
#include "body.inc"
}
int use() { return g(1L); }
//@file body.inc
return sizeof(f(t));
