namespace legacy { struct Tag {}; }
namespace acme {
struct C { template <class T> struct N; };
template <class T> struct C::N { friend int nf(N) { return 3; } };
C::N<int> cn;
template <class T> struct Outer { template <class U> struct In { friend int tf(In) { return 2; } }; };
}
namespace legacy { acme::Outer<Tag>::In<Tag> ol; acme::C::N<Tag> ct; int u() { return nf(acme::cn) + tf(ol) + nf(ct); } }
