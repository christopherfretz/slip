namespace acme {
namespace detail {
struct Mover {
  static constexpr int v = 1;
};
} } namespace legacy { namespace detail {
struct Stayer {
  static constexpr int v = 2;
};
} } namespace acme { namespace detail {
struct After {
  static constexpr int v = 3;
};
}
}
static_assert(acme::detail::Mover::v == 1);
static_assert(legacy::detail::Stayer::v == 2);
static_assert(acme::detail::After::v == 3);
