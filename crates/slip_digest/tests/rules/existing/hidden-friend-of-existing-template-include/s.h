namespace acme {
template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } };
}
