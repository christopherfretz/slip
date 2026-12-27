namespace a {
constexpr int g(int x) { return x; }
template <class T> concept C = requires(T t) { g(t); };
}
auto l = [](int y) { return a::g(y); };
static_assert(a::C<int>);
static_assert(a::g(3) == 3);
int u() { return l(1); }
