// p70c: p70b plus a second class that moves, with the step the item proposes (stay legacy::proj::Flags).
#include <cassert>
#include <cstdint>
#include <memory>
namespace legacy::proj {
struct Flags {
    std::uint8_t v = 0;
    void set(std::uint8_t x) { assert(x < 0x1f); v = x; }
};
struct Other { int n = 0; };
}  // namespace legacy::proj
int main() {
    auto f = std::make_shared<legacy::proj::Flags>(); f->set(3);
    auto o = std::make_shared<legacy::proj::Other>();
    return f->v == 3 ? o->n : 1;
}
