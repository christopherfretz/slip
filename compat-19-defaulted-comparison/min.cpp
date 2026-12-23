namespace n { template<class T> constexpr bool operator==(const T&, const T&) { return true; } }
using namespace n;
struct L { bool operator!=(const L&) const = default; };
bool b = L{} != L{};
