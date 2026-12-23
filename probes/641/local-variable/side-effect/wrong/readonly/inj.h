#include <type_traits>
#include <utility>
#include <vector>
struct Tag { };
constexpr int flag(Tag);
template <class T> struct Inj { static constexpr int v = 1; friend constexpr int flag(Tag) { return 1; } };
template <class T, int = flag(T{})> int pick(int) { return 50; }
template <class T> int pick(...) { return 7; }
