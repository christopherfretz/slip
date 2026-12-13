#pragma once
namespace legacy {
struct Keep { int k = 1; };
namespace detail {
struct Impl { virtual ~Impl(); int f() const; };
}
}
