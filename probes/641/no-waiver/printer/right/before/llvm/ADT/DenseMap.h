#pragma once
#include <utility>
namespace llvm { namespace detail { template <class K, class V> struct DenseMapPair : std::pair<K, V> { }; } }
