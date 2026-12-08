// Review probe (WP-362): the found set {using M::fn, MidFn::fn, ZFn::fn}
// of an implicit dependent member reference, every element and the owner
// inside the renamed namespace. Equal under `relocate legacy => :: acme`.
namespace legacy {
struct BaseFn { static constexpr int fn(long) { return 6; } };
struct MidFn { static constexpr int fn(int) { return 7; } };
struct ZFn { static constexpr int fn(short) { return 5; } };
struct OtherFn { };
template <class M> struct Mid : M, MidFn, ZFn {
  using M::fn;
  using MidFn::fn;
  using ZFn::fn;
  template <class X> struct N : X {
    static constexpr int v = fn(0);
  };
};
constexpr int w = Mid<BaseFn>::N<OtherFn>::v;
}
