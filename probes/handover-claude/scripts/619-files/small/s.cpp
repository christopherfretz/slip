template<class T> concept C = requires { typename T::x; };
struct S {};
static_assert(!C<S>);
