// Cause G. Expected: the closure type of the lambda in the default argument,
// instantiated by the call in g(), has a declared key in Kiln, so the units
// of its members (__invoke, the conversion to function pointer) are
// determinate. Observed (LLVM hasNItems, STLExtras.h): `undeclared_local`
// on <default_argument>, function, resolved and operands units.
namespace old_root {
template <class It, class Pred = bool (*)(const int &)>
bool hasN(It b, It e, unsigned n,
          Pred &&p = [](const int &) { return true; }) {
  for (; n && b != e; ++b)
    if (p(*b)) --n;
  return n == 0;
}
} // namespace old_root
bool g(const int *a) { return old_root::hasN(a, a + 2, 1); }
