// spec: §5.4 rule 5
// WP-369 (Kiln KM-2 r5): bytes that take in a whole invocation which runs
// `_Pragma("push_macro(...)")` or uses `__COUNTER__` are no range, so a
// script cannot replace them: replacing `d(SAVE 2)` would drop the push
// (and `w`'s `X`, which the `pop_macro` gives back, would change), and
// replacing `d(NEXT + 0)` would change the value of `w`'s `__COUNTER__`.
// Their extents are null: a script has no range of them to replace
// (`replace` of the null range throws invalid_handle) and nothing is
// recorded; the plain call `d(5 + 0)` is deleted.
#include <slip/meta.h>

using namespace slip;

consteval std::string num(unsigned long long n) {
  return n < 10 ? std::string(1, static_cast<char>('0' + n))
                : num(n / 10) + static_cast<char>('0' + n % 10);
}

consteval std::string outcome(range r) {
  try {
    replace(r, code{});
    return "returned";
  } catch (const error& e) {
    switch (e.code()) {
      case errc::invalid_handle: return "invalid_handle";
      case errc::not_editable: return "not_editable";
      default: return "errc " + num(static_cast<unsigned>(e.code()));
    }
  }
}

consteval void transform() {
  std::vector<info> calls = calls_to(lookup("d")[0]);
  for (unsigned i = 0; i < calls.size(); ++i) {
    range r = extent_of(calls[i]);
    std::string c = "call #" + num(i) + (r ? " extent" : " extent: null");
    report(severity::note, c + ", replace: " + outcome(r));
  }
}
