// Cause B. Move `X` from old_root to new_root, keep the stream operator
// template in old_root. Pre: ADL for `x` reaches old_root, deduction of
// old_root::operator<< <std::ostream&, X> is attempted and fails
// (OStream is a reference). Post: no attempt. The selection of
// PrintValue (and of the operator<< finally called) is the same.
// Expected: Kiln records the outer substitution's outcome (deduced
// arguments, success, selections inside it) separately from the
// candidates it attempted, so a lost failed attempt does not change it.
// Observed: the outer key's evidence digest differs (R4), the attempt is
// `outer/unproven`.
#include <ostream>
#include <type_traits>
#include <utility>
namespace old_root {
struct stream {};
template <class OStream, class T>
std::enable_if_t<!std::is_reference_v<OStream> &&
                     std::is_base_of_v<stream, OStream>, OStream &&>
operator<<(OStream &&os, const T &) { return std::move(os); }
struct X {};   // moves to new_root
inline std::ostream &operator<<(std::ostream &o, const X &) { return o; } // moves too
} // namespace old_root
struct Printer {
  template <class T,
            class = decltype((void)(std::declval<std::ostream &>() << std::declval<const T &>()))>
  static void PrintValue(const T &v, std::ostream *os) { *os << v; }
};
void use(std::ostream &o) { Printer::PrintValue(old_root::X{}, &o); }
