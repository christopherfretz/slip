#pragma once
#include <vend.h>
namespace legacy {
namespace proj { namespace fmt {
class IntCodec : public vend::data::CodecBase { public: static int size() { return 4; } };
} }
namespace vend { namespace data {
template <> struct Codec<int> : public proj::fmt::IntCodec {};
} }
}
