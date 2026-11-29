struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T> struct M { int a[sizeof(typename T::X)]; };
M<n::S> m;
