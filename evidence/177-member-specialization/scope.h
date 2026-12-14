#pragma once
namespace legacy { int moved(); }
#define OPEN namespace legacy { namespace detail {
#define CLOSE } }
OPEN
template <class T> struct Keep;
template <> struct Keep<float> { static constexpr const char *member = "x"; };
struct Lift { static int value() { return 2; } };
CLOSE
