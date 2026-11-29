
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define LAM_EQ(x, y) ([&] { return (x) == (y); }())
template <class T>
bool fn_lam(T a) {
    bool d = [&] { return a == a; }();
    bool m = LAM_EQ(a, a);
    return d && m;
}
template <class T>
struct Outer {
    template <class U>
    bool mem_lam(T t, U u) const {
        bool d = [&] { return t == u; }();
        bool m = LAM_EQ(t, u);
        return d && m;
    }
};
bool r1 = fn_lam(lib::A{});
bool r2 = Outer<lib::A>{}.mem_lam(lib::A{}, lib::A{});
