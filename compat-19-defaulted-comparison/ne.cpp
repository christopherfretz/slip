namespace n { template<class T> constexpr bool operator==(const T&, const T&) { return true; } }
int main() { using namespace n; struct L { int e; bool operator!=(const L&) const = default; }; return L{} != L{} ? 50 : 7; }
