
namespace lib {
struct A { int v; };
A operator+(A x, A y) { return {x.v + y.v}; }
enum E { e1 = 1, e2 = 2 };
}
#define MAKE_GLAM() ([](auto x, auto y) { return x + y; })
#define CALL_GLAM(g, x, y) ((g)((x), (y)))

auto g_direct = [](auto x, auto y) { return x + y; };
auto g_macro = MAKE_GLAM();

lib::A a1 = g_direct(lib::A{1}, lib::A{2});
int e1 = g_direct(lib::e1, lib::e2);

lib::A a2 = CALL_GLAM(g_macro, lib::A{3}, lib::A{4});
int e2 = CALL_GLAM(g_macro, lib::e1, lib::e2);

template <class T>
struct Holder {
    template <class U>
    auto run(T t, U u) const {
        auto inner = [](auto p, auto q) { return p + q; };
        return inner(t, u);
    }
};
lib::A a3 = Holder<lib::A>{}.run(lib::A{5}, lib::A{6});
int e3 = Holder<lib::E>{}.run(lib::e1, lib::e2);
