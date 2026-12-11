namespace legacy {
constexpr int real_fn() { return 1; }
}
static_assert(legacy::real_fn() == 1);
