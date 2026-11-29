struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T> struct UDO : T { using typename T::X; };
UDO<n::S> udo;
