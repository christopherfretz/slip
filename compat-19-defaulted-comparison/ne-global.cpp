template<class T> constexpr bool operator==(const T&, const T&) { return true; }
struct L { int e; bool operator!=(const L&) const = default; };
int main() { return L{} != L{} ? 50 : 7; }
