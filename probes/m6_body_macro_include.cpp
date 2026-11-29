char f(int);
#ifdef B
long f(long);
#endif
namespace ns {
#define OPEN template <class T> int g(T t) {
OPEN
#include "body.inc"
}
int use() { return g(1L); }
}
//@file body.inc
return sizeof(f(t));
