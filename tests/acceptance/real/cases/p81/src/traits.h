#pragma once
#include <vend.h>
namespace legacy {
namespace proj {
namespace ext {

namespace VW = vend::wire;

class Traits : public vend::wire::Base
{
public:
    static const VW::type_t KIND = VW::T_OWN;
    int append(VW::field_t f) const override;
};

}
}
}
