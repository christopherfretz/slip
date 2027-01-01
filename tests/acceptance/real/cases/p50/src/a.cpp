#include <vend.h>
namespace legacy { namespace proj {
struct H {
    template <typename T> static int pack(T t);
};
template <typename T>
int H::pack(T t)
{
    namespace VW = vend::wire;
    return t + VW::F;
}
} }
int main() { return legacy::proj::H::pack(-1); }
