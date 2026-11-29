struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct h { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> requires C<int, typename T::h> struct RQ { int a; };
RQ<n::S> rq;
