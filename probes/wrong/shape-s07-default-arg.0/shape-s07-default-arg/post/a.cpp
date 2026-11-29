namespace acme {
constexpr int kD = 4;
struct Tag {};
constexpr int pick(Tag) { return 5; }
} namespace legacy {
constexpr int h(int a = acme::kD, int b = acme::pick(acme::Tag{})) { return a + b; }
}
static_assert(legacy::h() == 9);
