namespace legacy {
constexpr int Mine = 6;
}
namespace user {
using legacy::Mine;
constexpr int g() { return Mine; }
}
static_assert(user::g() == 6);
