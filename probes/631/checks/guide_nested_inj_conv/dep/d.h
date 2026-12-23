struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
inline int n = 7;
template <class T> struct Reg { static const int v; };
template <class T> const int Reg<T>::v = (n = 50);
template <class T> constexpr int f(bool b) { if (b) return *&Reg<T>::v; return 1; }
struct B { };
constexpr int hit(const B&) { return 1; }
template <class T> struct Tr { static constexpr int value = 1; };
template <class T> struct G { template <class U> G(U) { } };
template <class T> G(T, int) -> G<int>;
template <class T> requires (requires { requires sizeof(hit(T{})) == 4; }) G(T) -> G<int>;
namespace legacy { }
namespace acme { constexpr int hit(const Inj<int>&) { return 1; } }
