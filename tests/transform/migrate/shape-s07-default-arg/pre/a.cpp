namespace legacy {
constexpr int kD = 4;
struct Tag {};
constexpr int pick(Tag) { return 5; }
constexpr int h(int a = kD, int b = pick(Tag{})) { return a + b; }
}
static_assert(legacy::h() == 9);
