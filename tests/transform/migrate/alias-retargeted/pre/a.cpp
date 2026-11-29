namespace legacy {
namespace sub {
constexpr int Mine = 8;
}
}
namespace L = legacy::sub;
static_assert(L::Mine == 8);
