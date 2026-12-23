#pragma once
#include <utility>
namespace mason { namespace detail { template <class K, class V> struct DenseMapPair : std::pair<K, V> { }; } }
