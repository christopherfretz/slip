using info = decltype(^^int);
template<class T> constexpr info r1 = ^^T;  // operand, template parameter
template<class T> constexpr info r2 = ^^T::a;  // operand, member of a template parameter
template<class T> constexpr auto c1 = &T::a;  // control
struct S { int a; };
constexpr info u1 = r1<S>, u2 = r2<S>;
constexpr auto u3 = c1<S>;
