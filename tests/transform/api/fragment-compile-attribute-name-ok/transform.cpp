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
  expect_unsupported([&] { return attribute<"nodiscard">(); });
  expect_unsupported([&] { return attribute<"gnu::always_inline">(); });
  expect_unsupported([&] { return attribute<"deprecated(\"use new\")">(); });
  expect_unsupported([&] { return attribute<"assume(${x})">(c); });
  expect_unsupported([&] { return declaration<"[[noreturn]] void ${f:name}();">(c); });
  expect_unsupported([&] {
    return declaration<"[[gnu::unused, nodiscard]] int ${x:name};">(c);
  });
  expect_unsupported([&] {
    return declaration<"[[using gnu : const, pure]] int ${f:name}();">(c);
  });
  expect_unsupported([&] { return statement<"[[likely]] return ${x};">(c); });
  report(severity::note, "ok");
}
