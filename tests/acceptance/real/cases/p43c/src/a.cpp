#include "kit.h"
#include <vend.h>
int main()
{
    using namespace legacy;

    namespace K = proj::kit;
    return K::f() - 1 + vend::v() + proj::keep();
}
