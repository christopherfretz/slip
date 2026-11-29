int f(int);
#ifdef B
char f(long);
#endif
namespace ns {
template <class T> int g(T)
#include "body.inc"
}
int u = ns::g(1);
//@file body.inc
{ return sizeof(f(1L)); }
