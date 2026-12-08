// Review probe (WP-362): the found set mixes a declaration the rule moves
// (legacy::MidFn::fn) with one it does not (::AFn::fn); the template is
// outside the renamed namespace. Equal under `relocate legacy => :: acme`.
struct AFn { static constexpr int fn(short) { return 5; } };
namespace legacy {
struct MidFn { static constexpr int fn(int) { return 7; } };
}
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct OtherFn { };
template <class M> struct Mid : M, legacy::MidFn, AFn {
  using M::fn;
  using legacy::MidFn::fn;
  using AFn::fn;
  template <class X> struct N : X {
    static constexpr int v = fn(0);
  };
};
constexpr int w = Mid<BaseFn>::N<OtherFn>::v;
