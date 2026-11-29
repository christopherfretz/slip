
namespace n {
template <class T> concept C = true;
struct Base { int bx; Base(int x) : bx(x) {} };
struct Derived : Base {
    int y;
    Derived(int x) : Base(x), y(x) {}
    Derived operator+(Derived o) const { return Derived(y + o.y); }
};
template <class T> struct Tpl { T v; };
template <> struct Tpl<int> { int v; };
void fwd();
unsigned long long operator""_u(unsigned long long v) { return v; }
}
namespace u_ns {
void only_using() {}
}
void n::fwd() {}
namespace alias_n = n;
using namespace alias_n;
using u_ns::only_using;
struct Agg {
    int a;
    friend struct n::Base;
};
template <n::C T> int use_c(T) { return 0; }
int run() {
    struct n::Base b(1);
    n::Derived d1(1), d2(2);
    n::Derived d3 = d1 + d2;
    n::Tpl<int> t{d3.y};
    Agg ag{ .a = t.v };
    only_using();
    goto done;
done:
    return ag.a + b.bx + use_c(1) + (int)5_u;
}
