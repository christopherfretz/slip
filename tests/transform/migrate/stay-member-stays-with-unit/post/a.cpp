namespace legacy {
struct Unit {
  struct Inner {
    static constexpr int v = 10;
  };
  static constexpr int a();
  static constexpr int b();
};
}
namespace acme {
constexpr int mover() { return 1; }
} namespace legacy {
constexpr int Unit::a() { return Inner::v; }
}
constexpr int legacy::Unit::b() { return 20; }
static_assert(legacy::Unit::a() == 10);
static_assert(legacy::Unit::b() == 20);
static_assert(acme::mover() == 1);
