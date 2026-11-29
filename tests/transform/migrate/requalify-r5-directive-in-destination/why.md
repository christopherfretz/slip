09 §6.2 R5 (c1), §2 (closure): the closure of `acme` follows using-directives
inside `acme`, so `ext::helper` nominated by `using namespace ext;` in `acme`
captures unqualified `helper` in moving code.
Pre-image: global `helper() == 1`; read-only `ext::helper() == 2` with
`namespace acme { using namespace ext; }`; moved `legacy::g()` calls `helper()`.
Post-image: `helper()` becomes `::helper()` (R4). Wrong edit: keeping `helper()`
calls `ext::helper() == 2`, failing `static_assert(acme::g() == 1)`.
