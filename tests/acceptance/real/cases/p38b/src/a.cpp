// p38b: p38 with -DNDEBUG (assert expands to nothing).
#include <cassert>
#include <cstdint>
namespace legacy::proj {
struct Flags {
    std::uint8_t v = 0;
    void set(std::uint8_t x) { assert(x < 0x1f); v = x; }
};
}  // namespace legacy::proj
int main() { legacy::proj::Flags f; f.set(3); return f.v == 3 ? 0 : 1; }
