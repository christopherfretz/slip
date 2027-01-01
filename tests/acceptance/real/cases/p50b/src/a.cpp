#include <vend.h>
namespace legacy { namespace proj {
inline int pack(int t)
{
    namespace VW = vend::wire;
    return t + VW::F;
}
} }
int main() { return legacy::proj::pack(-1); }
