#include "lib.h"
namespace legacy { namespace proj {
template <class T> struct Waiter { long ns = 5000; long f() { return conv<Nano,
                                                                         Micro>(ns); } };
long use() { return Waiter<int>().f(); }
} }
int main() { return (int)legacy::proj::use(); }
