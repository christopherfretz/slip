// Cause E. Move `S` (and its enum `Flags`) to new_root; Detail stays.
// Pre: unqualified lookup / ADL for `A | B` reaches old_root, where the
// using-declaration brings Detail::operator|; its deduction for <Flags>
// fails because is_enabled<Flags> does not match. Post (S in new_root):
// the operator is no longer found, so the failed attempt disappears.
// The holder is S::mask(), an inline member never odr-used in this TU.
// Expected: the attempt is judged like the body that holds it.
// Observed: `place/no-holder-unit` (no unit written for the holder).
#include <type_traits>
namespace old_root {
template <class E, class = void> struct is_enabled : std::false_type {};
template <class E>
struct is_enabled<E, std::enable_if_t<sizeof(E::LARGEST) >= 0>> : std::true_type {};
namespace Detail {
template <class E, class = std::enable_if_t<is_enabled<E>::value>>
E operator|(E l, E r) { return E(int(l) | int(r)); }
}
using Detail::operator|;
struct S {                       // moves to new_root
  enum Flags { A = 1, B = 2 };
  int bits = 0;
  int mask() const { return bits & (A | B); }  // not odr-used
};
} // namespace old_root
int main() { return 0; }
