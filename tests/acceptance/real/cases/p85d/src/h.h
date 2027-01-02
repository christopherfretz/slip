#pragma once
#include <vend.h>
namespace legacy::proj::hdr {
using namespace vend;
template <class T> struct Result { data::Box::Error e = data::Box::none; T v{}; };
}
