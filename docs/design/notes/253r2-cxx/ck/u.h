#pragma once
namespace acme { namespace a {} namespace b {} }
using namespace acme::a;
using namespace acme::b;
inline int u() { return SPELL(1); }
