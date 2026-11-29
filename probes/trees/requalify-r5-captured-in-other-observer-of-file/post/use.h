#pragma once
constexpr int helper() { return 1; }
namespace acme {
constexpr int g() { return ::helper(); }
}
