// p70b: p70 with <memory> (std::shared_ptr: libstdc++'s thread hooks, gthr-default.h), with the waiver.
#include <cassert>
#include <cstdint>
#include <memory>
namespace legacy::proj {
struct Flags {
    std::uint8_t v = 0;
    void set(std::uint8_t x) { assert(x < 0x1f); v = x; }
};
}  // namespace legacy::proj
int main() { auto f = std::make_shared<legacy::proj::Flags>(); f->set(3); return f->v == 3 ? 0 : 1; }
