#include "kit.h"
#include <vend.h>
#include <memory>
int main()
{
    using namespace legacy;

    namespace K = proj::kit;

    return K::Env::run([] {
        auto env = std::make_unique<K::Env>();
        return env->value() + vend::v();
    });
}
