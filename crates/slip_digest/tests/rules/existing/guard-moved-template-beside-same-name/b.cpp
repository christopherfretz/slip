namespace acme { namespace v { template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } }; S<int> vi; } }
namespace acme {
template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } };
S<int> si;
}
int u() { return hf(acme::v::vi) + hf(acme::si) + (acme::si == acme::si) + (acme::v::vi == acme::v::vi); }
