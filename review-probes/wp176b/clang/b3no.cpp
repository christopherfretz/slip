namespace bb { struct B {}; }
namespace on { struct Outer : bb::B { template <class T> struct M {}; }; }
namespace bb { int g(on::Outer::M<int>); }
int u = g(on::Outer::M<int>{});
