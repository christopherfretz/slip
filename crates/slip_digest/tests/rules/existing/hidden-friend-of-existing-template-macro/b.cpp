#define FRIENDLY(N) template <class T> struct N { friend int hf(N) { return 1; } friend bool operator==(N, N) { return true; } };
namespace acme { FRIENDLY(S) S<int> si; }
namespace acme { int g() { return 2; } }
int u() { return hf(acme::si) + (acme::si == acme::si) + acme::g(); }
