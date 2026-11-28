// A default argument that names an old-root entity. h stays (pinned), kD moves: the default
// argument is a written reference in h's unit, ctx = h (stays) -> R4: acme::kD. A default argument
// with an unqualified ADL call: pick(Tag{}) - Tag moves with pick; the default argument's context
// stays, found by ADL -> kept by R6a. Callers' digests write only "default argument 0" (by
// position), so h's own unit carries the proof. Post-image compiles and is equal.
#ifdef POST
namespace acme { constexpr int kD = 4; struct Tag {}; constexpr int pick(Tag) { return 5; } }
namespace legacy { constexpr int h(int a = acme::kD, int b = pick(acme::Tag{})) { return a + b; } }
#else
namespace legacy { constexpr int kD = 4; struct Tag {}; constexpr int pick(Tag) { return 5; }
                   constexpr int h(int a = kD, int b = pick(Tag{})) { return a + b; } }
#endif
static_assert(legacy::h() == 9);
int main() {}
