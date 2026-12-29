#include "lib.h"
namespace legacy { namespace proj {
template <class T> struct Waiter { T ns = 5000; long f(); };
template <class T> long Waiter<T>::f() { return conv<Nano, Micro>(ns); }   // dependent argument: lookup completes at instantiation
long use() { return Waiter<long>().f(); }
} }
int main() { return (int)legacy::proj::use(); }
