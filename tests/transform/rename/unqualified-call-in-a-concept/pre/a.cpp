namespace a {
constexpr int f(int x) { return x; }
template <class T> concept C = requires(T t) { f(t); };
}
auto l = [](int y) { return a::f(y); };
static_assert(a::C<int>);
static_assert(a::f(3) == 3);
int u() { return l(1); }
