
namespace ns {
struct Num {
    int v;
    operator int() const { return v; }
};
struct Ptr {
    int* p;
    operator int*() const { return p; }
};
}
int f(ns::Num c, ns::Ptr p) {
    int a = c + 1;
    int b = -c;
    int d = p[0];
    int e = (int)c + 1;
    int g = c.operator int() + 1;
    return a + b + d + e + g;
}
