#pragma once
namespace acme {
struct Other {};
constexpr bool operator==(Other, Other) { return false; }
}
