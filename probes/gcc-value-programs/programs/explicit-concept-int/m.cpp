#include "d.h"
namespace legacy {
constexpr int k(Y, int) { return 7; }
template <class T> concept C = requires(T x) { k({1}, x); };
template <class T> constexpr int g(T) { return C<T> ? 7 : 50; }
}
int main() { return legacy::g(0); }
