// p75g: control for p75f: the same function with an empty asm statement.
#include <vend.h>
#include <cstddef>
namespace legacy::proj {
struct Wait {
    static void idle(std::size_t n);
};
inline void Wait::idle(std::size_t n)
{
    for (std::size_t i = 0; i < n; ++i) {
        __asm__ __volatile__("");
    }
}
}  // namespace legacy::proj
int main() { legacy::proj::Wait::idle(2); return 0; }
