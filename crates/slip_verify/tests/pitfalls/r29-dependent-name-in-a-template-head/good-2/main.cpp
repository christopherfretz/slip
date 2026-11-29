struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct h { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> struct DE { T t; };
template <class T> explicit(sizeof(typename T::h) > 0) DE(T) -> DE<T>;
DE de{n::S{}};
