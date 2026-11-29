#include <cstdio>
struct Base {};
struct Box : Base {};
struct Holder { static constexpr Box v{}; };
constexpr bool operator&&(Base, Base) { return true; }
namespace NS { constexpr bool operator&&(Box, Box) { return false; } }
namespace NS {
template <class... Ts> requires (Ts::v && ...) int f(Ts...) { return 1; }
template <class... Ts> int f(Ts...) { return 2; }
}
int main() { printf("NS=%s: f(Holder,Holder) = %d (1: constraint true via ::operator&&, 2: false via NS::operator&&)\n", NSNAME, NS::f(Holder{}, Holder{})); }
