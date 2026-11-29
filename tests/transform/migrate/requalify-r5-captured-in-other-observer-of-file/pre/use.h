#pragma once
constexpr int helper() { return 1; }
namespace legacy {
constexpr int g() { return helper(); }
}
