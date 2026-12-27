template<class T> concept C = requires(T t) { hit(t); };
struct S {};
static_assert(!C<S>);
