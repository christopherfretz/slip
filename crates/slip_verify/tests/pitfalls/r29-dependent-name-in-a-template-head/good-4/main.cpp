struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct h { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <int...> struct W {};
template <class T, C<typename T::h> auto V> using AT = W<V>;
AT<n::S, 1> at;
