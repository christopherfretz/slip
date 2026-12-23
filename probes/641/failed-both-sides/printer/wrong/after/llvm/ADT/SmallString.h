#pragma once
#include <string>
namespace mason { template <class T> struct SmallVectorImpl { std::string s; const char *data() const { return s.data(); } size_t size() const { return s.size(); } }; template <unsigned N> struct SmallString : SmallVectorImpl<char> { }; }
