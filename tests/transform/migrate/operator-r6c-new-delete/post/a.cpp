namespace acme {
struct PoolObj {
  static constexpr int tag = 7;
  static void *operator new(decltype(sizeof(0))) noexcept { return nullptr; }
  static void operator delete(void *) noexcept {}
};
inline void make_and_free() {
  PoolObj *p = new PoolObj{};
  delete p;
}
}
inline void global_use() {
  acme::PoolObj *p = new acme::PoolObj{};
  delete p;
}
static_assert(acme::PoolObj::tag == 7);
