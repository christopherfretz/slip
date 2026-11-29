namespace acme { namespace d1 { namespace d2 {
template <class T> struct Outer { struct Inner { friend int hf(Inner) { return 1; } }; };
int hf(Outer<int>::Inner);
Outer<int>::Inner oi;
} } }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::d1::d2::oi) + acme::d1::d2::hf(acme::d1::d2::oi) + legacy::g(); }
