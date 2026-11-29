namespace acme { namespace v { template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } }; S<int> vi; } }
namespace legacy {
template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } };
S<int> si;
}
int u() { return hf(acme::v::vi) + hf(legacy::si) + (legacy::si == legacy::si) + (acme::v::vi == acme::v::vi); }
