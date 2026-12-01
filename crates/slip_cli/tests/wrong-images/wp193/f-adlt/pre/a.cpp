namespace other { struct S {}; constexpr int acme(S) { return 1; } }
namespace legacy { constexpr int g() { return 2; } }
template <class T> constexpr int h(T t) { return acme(t); }
static_assert(h(other::S{}) == 1);
