template<class T> concept C = requires(T t) { t.x(); };
struct S {};
static_assert(!C<S>);
