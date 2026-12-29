#include "lib.h"
namespace acme { namespace proj {
template <class T> struct Waiter { long ns = 5000; long f() { return ::legacy::conv<::legacy::Nano,
                                                                         ::legacy::Micro>(ns); } };
long use() { return Waiter<int>().f(); }
} }
int main() { return (int)acme::proj::use(); }
