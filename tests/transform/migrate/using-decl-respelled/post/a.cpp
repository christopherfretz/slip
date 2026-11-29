namespace acme {
constexpr int Mine = 6;
}
namespace user {
using acme::Mine;
constexpr int g() { return Mine; }
}
static_assert(user::g() == 6);
