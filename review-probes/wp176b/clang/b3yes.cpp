namespace bb { struct B {}; }
namespace on { struct Outer : bb::B { struct Inner; template <class T> struct M {}; }; struct Outer::Inner : Outer {}; }
namespace bb { int f(on::Outer::Inner); int g(on::Outer::M<on::Outer>); }
int u = f(on::Outer::Inner{}) + g(on::Outer::M<on::Outer>{});
