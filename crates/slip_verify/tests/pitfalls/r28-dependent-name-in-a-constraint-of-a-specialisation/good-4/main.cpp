struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct h { int m; }; }; }
template <class T> struct UDO : T { using typename T::h; };
UDO<n::S> udo;
