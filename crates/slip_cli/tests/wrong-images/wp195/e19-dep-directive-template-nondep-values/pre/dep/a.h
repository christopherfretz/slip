#pragma once
namespace other { constexpr int h(int) { return 2; } }
namespace acme { using namespace other; }
