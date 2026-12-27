struct E { int v; };
template<class T> constexpr bool operator==(const T&, const T&) { return true; }
template<class T> requires ([] { struct L { E e; bool operator==(const L&) const = default; }; return L{} == L{} ? 7 : 50; }() == 7) int h(T) { return 7; }
int g() { return h(0); }
int main() { return g(); }
