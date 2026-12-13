# q5: out-of-line member of a class carried whole into the new namespace

Rule: `legacy` to `acme`. Policy: `legacy::Keep` stays, so `legacy` is
split; `legacy::detail::Impl` moves with every opening that declares it.

`a.cpp` defines `legacy::detail::Impl::~Impl()` and
`legacy::detail::Impl::f()` at file scope (a.cpp+15, +52). Expected:
`acme::detail::Impl::~Impl() {}` and `int acme::detail::Impl::f() const`,
both well-formed at file scope.

Seen (`with_split_segments`): `kiln_qualifier_unstable` on both
declarators. Kiln: `check_member_class_placement`. With `opening_split`, it
refuses when every redeclaration of the owning class is in a renamed opening
(`all_carried`).

Slice shape: `llvm::vfs::detail::DirIterImpl::~DirIterImpl`,
`llvm::ThreadPoolStrategy::compute_thread_count`.

Request: certify the qualified out-of-line member declarator when the whole
class lands in the projected namespace.
