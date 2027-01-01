#include "kit.h"
#include <vend.h>
#include <memory>
int main()
{


    namespace K = legacy::proj::kit;

    return K::Env::run([] {
        auto env = std::make_unique<K::Env>();
        return env->value() + legacy::vend::v();
    });
}
