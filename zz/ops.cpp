namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } }
namespace app {
struct H { int v; friend bool operator<(H, H) { return true; } };
struct M { int v; bool operator+(M) const { return true; } };
bool operator+(M, int) { return false; }
enum class E { a, b };
enum U { u1, u2 };
struct C { operator int() const { return 1; } };
#define ADD(x, y) ((x) + (y))
bool t1(lib::A a, lib::A b) { return a == b; }
bool t2(H a, H b) { return a < b; }
bool t3(M a, M b) { return a + b; }
bool t4(M a) { return a + 1; }
bool t5(E a, E b) { return a == b; }
int t6(C c) { return c + 1; }
int t7(C c) { return ADD(c, 2); }
template <class... T> auto t8(T... x) { return (x + ...); }
lib::A u8 = t8(lib::A{}, lib::A{}, lib::A{});
int u9 = t8(u1, u2, u1);
}
