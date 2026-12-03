namespace other { struct S {}; constexpr int acme(S) { return 1; } }
namespace legacy { constexpr int g() { return 2; } }
template <class T> constexpr int h(T t) { return acme(t); }
constexpr bool zz_check_0 = h(other::S{}) == 1;
