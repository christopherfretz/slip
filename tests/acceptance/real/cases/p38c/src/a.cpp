// p38c: p38 with the function name printed explicitly through __PRETTY_FUNCTION__.
#include <cstdio>
#include <cstdint>
namespace legacy::proj {
struct Flags {
    std::uint8_t v = 0;
    void set(std::uint8_t x) { if (x >= 0x1f) std::puts(__PRETTY_FUNCTION__); v = x; }
};
}  // namespace legacy::proj
int main() { legacy::proj::Flags f; f.set(3); return f.v == 3 ? 0 : 1; }
