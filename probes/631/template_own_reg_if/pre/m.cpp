#include "d.h"
namespace legacy { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
template <class T> int g(T) { if constexpr (legacy::C<T>) return 50; else return n; }
int main() { return g(legacy::E{}); }
