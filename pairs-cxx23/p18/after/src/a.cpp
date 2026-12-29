#include "lib.h"
namespace acme { namespace proj {
template <class T> struct Waiter { T ns = 5000; long f(); };
template <class T> long Waiter<T>::f() { return conv<::legacy::Nano, ::legacy::Micro>(ns); }   // dependent argument, as in p12
long other() { return 1; }                                                   // Waiter is never instantiated here
} }
int main() { return (int)acme::proj::other() - 1; }
