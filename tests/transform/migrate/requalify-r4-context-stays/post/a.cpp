namespace acme {
namespace sub {
constexpr int Mine = 4;
}
}
namespace legacy {
namespace sub {
constexpr int pinned() { return acme::sub::Mine; }
}
}
static_assert(legacy::sub::pinned() == 4);
