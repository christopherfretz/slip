#include "d.h"
namespace acme { struct E { int v; }; }
template <class T> int g(T) { if constexpr (C<T>) return 50; else return n; }
int main() { return g(acme::E{}); }
