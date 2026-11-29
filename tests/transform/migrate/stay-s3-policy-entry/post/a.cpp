namespace acme {
constexpr int moved() { return 1; }
} namespace legacy {
constexpr int pinned() { return 2; }
} namespace acme {
constexpr int caller() { return moved() + legacy::pinned(); }
}
static_assert(legacy::pinned() == 2);
static_assert(acme::caller() == 3);
