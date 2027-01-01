#include <vend.h>
namespace legacy { namespace proj {
namespace VW = vend::wire;
inline int pack(int t)
{
    return t + VW::F;
}
} }
int main() { return legacy::proj::pack(-1); }
