#pragma once
namespace ext { struct Switch { const char* name; bool on() const { return name[0] != 0; } }; }
#define SWITCH(n) static ::ext::Switch n{#n}
namespace legacy::vend { struct Tag { int v = 3; }; }
