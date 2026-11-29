namespace legacy {
template <typename T>
struct Box {
  T val;
  static constexpr int tag = 1;
};
template <typename T>
Box(T) -> Box<T>;
struct Mover {
  int v;
};
template <>
struct Box<Mover> {
  static constexpr int tag = 2;
};
template <typename T>
struct Box<T *> {
  static constexpr int tag = 3;
};
}
static_assert(legacy::Box<int>::tag == 1);
static_assert(decltype(legacy::Box{1})::tag == 1);
static_assert(legacy::Box<legacy::Mover>::tag == 2);
static_assert(legacy::Box<int *>::tag == 3);
