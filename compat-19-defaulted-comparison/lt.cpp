#include <compare>
template<class T> constexpr std::strong_ordering operator<=>(const T&, const T&) { return std::strong_ordering::equal; }
struct L { int e; bool operator<(const L&) const = default; };
int main() { return L{} < L{} ? 50 : 7; }
