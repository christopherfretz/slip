// TemplateTables `dependent_using_owner` (WP-353): the owner of `fn()` in
// `N::v` is the member class template `Mid2`, which the rule renames.
struct BaseFn { static constexpr int fn() { return 6; } };
struct MidFn { static constexpr int fn() { return 7; } };
struct OtherFn { static constexpr int fn() { return 9; } };
template <class T> struct O : T {
  using T::fn;
  template <class M> struct Mid2 : M {
    using M::fn;
    template <class X> struct N : X {
      static constexpr int v = fn();
    };
  };
};
