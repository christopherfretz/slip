#include "lib.h"
namespace legacy { namespace proj {
template <class T> struct Waiter { long ns = 5000; long f(); };
template <class T> long Waiter<T>::f() { return conv<Nano, Micro>(ns); }   // argument not dependent: lookup completes at the definition
long other() { return 1; }                                                   // Waiter is never instantiated here
} }
int main() { return (int)legacy::proj::other() - 1; }
