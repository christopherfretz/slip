#pragma once
#include <cstddef>
namespace ext { namespace it { struct Base { int v = 1; }; } }
namespace legacy { namespace proj { namespace ts { namespace cont {
using namespace ext::it;
struct It : Base { };
} } } }
