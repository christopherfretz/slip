#pragma once
namespace legacy { struct B { int n; }; struct R : B { }; inline constexpr int name_of(const B &) { return 1; }
}
