// p75e: p75d without the read-only fence macro: only the non-empty asm statement.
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
        __asm__ __volatile__("pause");
    }
}
}  // namespace legacy::proj
int main() { legacy::proj::Wait::idle(2); return legacy::proj::Wait{}.date(0).d; }
