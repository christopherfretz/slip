template<class T> concept C = requires { typename T::x; };
struct S {};
template<class T> auto h(T) -> decltype(typename T::y(), C<T>);
template<class T, class = decltype(1 / int(C<T>)), class = typename T::y> int h(T, int = 0);
int h(...);
int k() { return h(S{}); }
