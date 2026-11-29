namespace acme {
namespace sub {
constexpr int Mine = 8;
}
}
namespace L = acme::sub;
static_assert(L::Mine == 8);
