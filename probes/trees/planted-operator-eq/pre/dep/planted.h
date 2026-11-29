#pragma once
namespace acme {
struct Other {
  int v;
};
constexpr bool operator==(Other a, Other b) { return a.v == b.v; }
}
