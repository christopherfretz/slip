struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct h { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> C<typename T::h> auto vt = 0;
int u = vt<n::S>;
