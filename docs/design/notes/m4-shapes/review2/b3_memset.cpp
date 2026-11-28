// A third B3 counterexample: every condition of §9.3 rule 5 holds in every observer (not an
// aggregate, not mutable, every constructor defined and initialising fast_ from the flag, every
// reference to fast_ a read, every unit examined), and the derived constant is still false at
// run time: reset() rewrites the object representation without naming the member.
#include <cstring>
struct Switch { constexpr explicit Switch(const char *) {} bool isOn() const; };
inline Switch flag("fast_path");
class Engine {
public:
  Engine() : fast_(flag.isOn()), n_(0) {}
  void reset() { std::memset(static_cast<void *>(this), 0, sizeof *this); }   // no reference to fast_
  int run() const { return fast_ ? n_ + 1 : n_; }    // folded to `n_ + 1` under "fast_ is true"
private:
  bool fast_;
  int n_;
};
static_assert(__is_trivially_copyable(Engine));    // no -Wnontrivial-memcall either
