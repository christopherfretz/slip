#pragma once
namespace legacy {
struct Status {
  int code;
};
constexpr Status ok(int c) { return {c}; }
}
