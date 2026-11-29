// spec: §7.8 rule 7
#include <slip/meta.h>

namespace {

template <class _Fn>
consteval void expect_unsupported(_Fn __fn) {
  bool __caught = false;
  try {
    (void)__fn();
  } catch (const slip::error& __e) {
    if (__e.code() != slip::errc::unsupported) throw;
    __caught = true;
  }
  if (!__caught) slip::report(slip::severity::error, "fragment did not throw unsupported");
}

}  // namespace

consteval void transform() {
  using namespace slip;
  code c;
  expect_unsupported([&] { return specifier<"override">(); });
  expect_unsupported([&] { return specifier<"final">(); });
  expect_unsupported([&] { return declaration<"void ${f:name}() override;">(c); });
  expect_unsupported([&] { return declaration<"struct ${S:name} final {};">(c); });
  expect_unsupported([&] { return declaration<"export module ${m:name};">(c); });
  expect_unsupported([&] { return declaration<"import ${m:name};">(c); });
  report(severity::note, "ok");
}
