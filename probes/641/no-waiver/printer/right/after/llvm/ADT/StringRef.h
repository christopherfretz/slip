#pragma once
#include <string>
namespace mason { struct StringRef { std::string s; std::string str() const { return s; } }; }
