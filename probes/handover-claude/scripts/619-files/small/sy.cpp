template<class T> concept C = requires { typename T::x; };
struct S { using x = int; };
static_assert(C<S>);
