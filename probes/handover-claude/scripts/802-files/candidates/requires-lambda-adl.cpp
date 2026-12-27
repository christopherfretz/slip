// The argument's class is local to a lambda in a requires-clause of a template.
// g++ 13, g++ 14, clang++ 19 at C++20 and C++23: 2. Kiln at both pins: 1.
namespace n {
constexpr int f(...) { return 1; }
template <class T> requires ([](auto a) { struct L { int v; }; return f(L{}, a); }(T()) == 2)
constexpr int k(T) { return 2; }
template <class T> constexpr int k(...) { return 1; }
template <class X, class Y> constexpr int f(X, Y) { return 2; }
}
int main() { return n::k<int>(0); }
