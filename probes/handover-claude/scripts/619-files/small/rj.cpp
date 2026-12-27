template<class T> concept C = requires { typename T::x; };
struct S {};
template<class T> requires C<T> int h(T);
int h(...);
int k() { return h(S{}); }
