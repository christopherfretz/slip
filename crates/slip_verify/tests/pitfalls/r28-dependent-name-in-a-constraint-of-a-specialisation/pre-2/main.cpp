struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() requires C<int, typename T::X> { return 0; }
int u = fb<n::S>();
