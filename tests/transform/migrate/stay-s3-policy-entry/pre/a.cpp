namespace legacy {
constexpr int moved() { return 1; }
constexpr int pinned() { return 2; }
constexpr int caller() { return moved() + pinned(); }
}
static_assert(legacy::pinned() == 2);
static_assert(legacy::caller() == 3);
