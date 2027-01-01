#include <vend.h>
namespace legacy::proj::fa {
    using namespace vend::wire;
    inline int g() { return v(); }
}
int main() { return legacy::proj::fa::g(); }
