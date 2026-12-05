#pragma once
namespace other { constexpr int h(long) { return 2; } }
namespace acme { using namespace ::other; }
