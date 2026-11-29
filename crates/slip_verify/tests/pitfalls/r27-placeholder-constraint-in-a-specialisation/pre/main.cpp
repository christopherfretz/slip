struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { C<typename T::X> auto v = 0; return v; }
int u = fb<n::S>();
