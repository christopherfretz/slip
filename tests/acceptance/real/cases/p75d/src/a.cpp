// p75d: p75 with a non-empty asm statement (a CPU pause hint) written in owned code, after the read-only fence macro,
// in an inline static member defined outside its class, in a loop.
#include <vend.h>
#include <cstddef>
namespace legacy::proj {
struct Wait {
    vend::Date date(int) const { return vend::Date{}; }
    static void idle(std::size_t n);
};
inline void Wait::idle(std::size_t n)
{
    for (std::size_t i = 0; i < n; ++i) {
        WRITE_SYNC();
        __asm__ __volatile__("pause");
    }
}
}  // namespace legacy::proj
int main() { legacy::proj::Wait::idle(2); return legacy::proj::Wait{}.date(0).d; }
