#pragma once
namespace z { namespace acme { constexpr int g() { return 1; } } }
namespace outer { using namespace z; }
constexpr int u() { return outer::acme::g(); }
constexpr bool zz_check_0 = u() == 1;
