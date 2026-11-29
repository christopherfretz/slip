#include <cstdio>
struct Base {};
struct Box : Base {};
struct Holder { static constexpr Box v{}; static constexpr Box w{}; };
constexpr bool operator&&(Base, Base) { return false; }
namespace acme { constexpr bool operator&&(Box, Box) { return true; } }
template <class T> constexpr bool flag = true;
namespace NS {
template <class T> concept C = flag<T> && !(T::v && T::w);
template <class T> int f(T) requires C<T> { return 1; }
template <class T> int f(T) { return 2; }
}
int main() { printf("%s: f(Holder) = %d (1: ::operator&&(Base,Base) chosen, 2: acme::operator&&(Box,Box) chosen)\n", NSS, NS::f(Holder{})); }
