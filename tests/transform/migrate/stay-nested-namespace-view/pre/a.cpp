namespace legacy {
namespace detail {
struct Mover {
  static constexpr int v = 1;
};
struct Stayer {
  static constexpr int v = 2;
};
struct After {
  static constexpr int v = 3;
};
}
}
static_assert(legacy::detail::Mover::v == 1);
static_assert(legacy::detail::Stayer::v == 2);
static_assert(legacy::detail::After::v == 3);
