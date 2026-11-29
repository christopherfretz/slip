
namespace m {
struct S { int v; };
int operator+(S a, S b) { return a.v + b.v; }
enum E { e1 = 1, e2 = 2 };
}
template <class T>
int combine(T a, T b) {
    m::S fixed{1};
    int non_dep = fixed + fixed;
    return non_dep + (a + b);
}
template <class T>
struct Box {
    int run(T a, T b) const { return a + b; }
};
int caller(m::S s, m::E e) {
    Box<m::S> bs;
    Box<m::E> be;
    return combine(s, s) + combine(e, e) + bs.run(s, s) + be.run(e, e);
}
