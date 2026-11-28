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
  expect_unsupported([&] { return declaration<"~${T:type}();">(c); });
  expect_unsupported([&] { return declaration<"~${T:type}() = default;">(c); });
  expect_unsupported([&] { return expression<"${p}->~${T:type}()">(c, c); });
  expect_unsupported([&] { return expression<"${o}.~${T:type}()">(c, c); });
  report(severity::note, "ok");
}
