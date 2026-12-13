#pragma once
namespace stdx {
namespace detail { template <typename L> int try_one(L &) { return 0; } }
template <typename... L> int try_all(L &...l) { int failed = 0; ((failed += detail::try_one(l)), ...); return failed; }
}
