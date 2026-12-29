#include "lib.h"
namespace acme { namespace proj {
template <class T> struct Waiter { long ns = 5000; long f(); };
template <class T> long Waiter<T>::f() { return ::legacy::conv<::legacy::Nano, ::legacy::Micro>(ns); }   // argument not dependent: lookup completes at the definition
long other() { return 1; }                                                   // Waiter is never instantiated here
} }
int main() { return (int)acme::proj::other() - 1; }
