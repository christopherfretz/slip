
namespace n {
struct Fn {
    int operator()(int x, int y) const { return x + y; }
};
}
int f(n::Fn g) {
    return g(1, 2);
}
