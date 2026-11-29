09 §6.2 R5 (c1), §2 (closure): the closure of `acme` walks inline namespaces
transitively, so `acme::v1::helper` captures unqualified `helper` in moving code.
Pre-image: global `helper() == 1`; read-only `acme::v1::helper() == 2` (`inline
namespace v1`); moved `legacy::g()` calls `helper()`.
Post-image: `helper()` becomes `::helper()` (R4). Wrong edit: keeping `helper()`
calls `acme::v1::helper() == 2`, failing `static_assert(acme::g() == 1)`.
