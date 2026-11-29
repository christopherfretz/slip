
namespace n {
struct Vec {
    int operator[](int i) const { return i; }
};
}
int f(n::Vec v) {
    return v[3];
}
