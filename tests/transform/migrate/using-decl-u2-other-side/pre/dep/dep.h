#pragma once
namespace ext {
constexpr int helper() { return 7; }
}
namespace legacy {
using ext::helper;
}
