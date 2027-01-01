#include "kit.h"
int main()
{
    using namespace legacy;

    namespace K = proj::kit;
    return K::f() - 1;
}
