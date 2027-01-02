// p75f: p75e without the member that names the read-only type: nothing before the asm statement is respelled.
#include <vend.h>
#include <cstddef>
namespace legacy::proj {
struct Wait {
    static void idle(std::size_t n);
};
inline void Wait::idle(std::size_t n)
{
    for (std::size_t i = 0; i < n; ++i) {
        __asm__ __volatile__("pause");
    }
}
}  // namespace legacy::proj
int main() { legacy::proj::Wait::idle(2); return 0; }
