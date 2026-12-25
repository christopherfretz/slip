#define XC a1
int g(int);
#define TWICE(x) (g(x) + g(x))
#define ONE(x) g(x)
#include "twice.inc"
#include "twice.inc"
struct S { int operator[](int); int operator()(int); S operator+(S); bool operator!=(S); bool operator==(const S&) const; int* begin(); int* end(); };
template<class T> int pt(T t) { return t + g(1); }
int use(S s) { TWICE(3 + 4); ONE(3 + 4); if (s != s) return s[1]; for (int x : s) g(x); s(2); return pt(1) + pt(2L) + int(s + s != s); }
[[noreturn]] void co(); auto lam = [k = g(1), &s = *new S](auto a, int b) mutable noexcept -> int { return a + k; };
void tr() { try { throw 1; } catch (int e) { throw; } catch (...) {} }
