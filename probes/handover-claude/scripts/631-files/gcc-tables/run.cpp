#include <string>
#include <cstdio>
using U = unsigned long;
struct S { const char *p; U n; constexpr S(const char *s) : p(s), n(std::char_traits<char>::length(s)) {} };
struct K { int k; constexpr K(int) : k(__builtin_is_constant_evaluated() ? 1 : 2) {} };
struct Row { S a; int i; }; struct RK { K a; int i; };
U get(); int getk();
extern U early; U early = get(); extern int earlyk; int earlyk = getk();
extern const Row t[] = {{"a", 1}}; extern const RK k[] = {{1, 1}}; extern const RK k1 = {1, 1};
U get() { return *(volatile const U *)&t[0].a.n; } int getk() { return *(volatile const int *)&k[0].i; }
int main() { printf("early %lu %d | k array %d, k one %d\n", early, earlyk, *(volatile const int *)&k[0].a.k, *(volatile const int *)&k1.a.k); }
