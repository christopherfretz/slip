
namespace n {
struct S { int v; };
S operator+(S a, S b) { return {a.v + b.v}; }
}
int f(n::S a, n::S b) {
    return (a + b).v;
}
