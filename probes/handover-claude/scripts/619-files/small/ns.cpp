template <class T> struct P { int v; bool operator<=>(const P&) const requires (sizeof(T)==4) = default; };
bool k() { return P<int>{} == P<int>{}; }
