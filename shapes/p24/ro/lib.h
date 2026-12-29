#pragma once
#include <sstream>
// Like a test helper: on failure, streams "expected throw: " #exception into a message object whose operator<< is a
// template over the argument type (here char[N], N set by the stringized text).
namespace legacy::vend { struct Missing {}; }
struct Msg { std::stringstream ss; template <class T> Msg& operator<<(const T& v) { ss << v; return *this; } };
#define CHECK_THROWS(expr, exc) \
    do { bool caught = false; try { expr; } catch (exc const&) { caught = true; } \
         if (!caught) { Msg m; m << "expected throw: " #exc; } } while (false)
