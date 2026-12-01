#pragma once
namespace acme { struct Mine { static constexpr int v = 1; }; }
struct Host {
#ifdef CFG_A
struct Mine { static constexpr int v = 2; };
#endif
static constexpr int get() { using namespace legacy; return acme::Mine::v; }
};
