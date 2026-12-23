#pragma once
#include <string>
namespace llvm { struct StringRef { std::string s; std::string str() const { return s; } }; }
