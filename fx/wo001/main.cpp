
namespace n {
struct S {
    int v;
    S operator+(S rhs) const { return {v + rhs.v}; }
};
}
int f(n::S a, n::S b) {
    return (a + b).v;
}
