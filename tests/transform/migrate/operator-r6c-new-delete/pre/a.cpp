namespace legacy {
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
  legacy::PoolObj *p = new legacy::PoolObj{};
  delete p;
}
static_assert(legacy::PoolObj::tag == 7);
