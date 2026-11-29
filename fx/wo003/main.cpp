
namespace n {
struct S {
    int v;
    S operator-() const { return {-v}; }
    S operator++(int) { return {v++}; }
};
S operator~(S s) { return {~s.v}; }
}
int f(n::S s) {
    n::S a = -s;
    n::S b = s++;
    n::S c = ~s;
    return a.v + b.v + c.v;
}
