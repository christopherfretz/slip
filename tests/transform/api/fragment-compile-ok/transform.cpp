// spec: §7.8
#include <slip/meta.h>

#if !defined(__slip_lib_meta_fragments)
#error "__slip_lib_meta_fragments must be defined"
#endif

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
  std::vector<code> cs{c};

  // Design 08 §5.2 examples.
  expect_unsupported([&] { return expression<"${g}(${x})">(c, c); });
  expect_unsupported([&] { return expression<"static_cast<bool>(${x})">(c); });
  expect_unsupported([&] {
    return declaration<"namespace ${ns:namespace} { ${m:declaration} }">(c, c);
  });
  expect_unsupported([&] { return statement<";">(); });
  expect_unsupported([&] { return declarator<"${e:name} = ${init}">(c, c); });
  expect_unsupported([&] { return attribute<"nodiscard">(); });
  expect_unsupported([&] {
    return type<"${v:template}<${alts:template_arguments}>">(c, cs);
  });
  expect_unsupported([&] { return expression<"${f}(${a:arguments})">(c, cs); });
  expect_unsupported([&] { return expression<"${move}(${x})">(c, c); });
  expect_unsupported([&] { return declarator<"*${p:name}">(c); });
  expect_unsupported([&] { return specifier<"noexcept">(); });
  expect_unsupported([&] { return declaration<"~${t:type}();">(c); });
  expect_unsupported([&] { return expression<"{ .${f:member} = ${v} }">(c, c); });
  expect_unsupported([&] {
    return declaration<"namespace ${ns:namespace} { ${m:declarations} }">(c, cs);
  });
  expect_unsupported([&] { return declaration<"using namespace ${ns:namespace};">(c); });
  expect_unsupported([&] {
    return statement<"{ ${a:statements} ${b:statements} }">(cs, cs);
  });

  // Design 08 §10 and §11 examples.
  expect_unsupported([&] { return statement<"${fatal}(${message});">(c, c); });
  expect_unsupported([&] {
    return declaration<
        "[[noreturn]] inline void ${fatal:name}(const char *${m:name}) { ${log}(${m:name}); "
        "${abort}(); }">(c, c, c, c);
  });
  expect_unsupported([&] { return declaration<"using ${s:name} = ${alts};">(c, c); });
  expect_unsupported([&] { return expression<"${visit}(${f}, ${o})">(c, c, c); });
  expect_unsupported([&] {
    return declaration<
        "auto operator()(const ${T:type} &${s:name}) const { return ${s:name}.${m:member}(); }">(
        c, c, c);
  });
  expect_unsupported([&] {
    return declaration<"struct ${v:name} { ${ops:declarations} };">(c, cs);
  });
  expect_unsupported([&] { return declarator<"${e:name} = ${bound}">(c, c); });
  expect_unsupported([&] { return declaration<"auto ${e:name} = ${b};">(c, c); });

  // Every C++26 keyword and alternative token (all 93 entries).
  expect_unsupported([&] {
    return declaration<
        "alignas alignof and and_eq asm auto bitand bitor bool break case catch "
        "char char16_t char32_t char8_t class co_await co_return co_yield compl "
        "concept const const_cast consteval constexpr constinit continue "
        "contract_assert decltype default delete do double dynamic_cast else "
        "enum explicit export extern false float for friend goto if inline int "
        "long mutable namespace new noexcept not not_eq nullptr operator or "
        "or_eq private protected public register reinterpret_cast requires "
        "return short signed sizeof static static_assert static_cast struct "
        "switch template this thread_local throw true try typedef typeid "
        "typename union unsigned using virtual void volatile wchar_t while xor "
        "xor_eq">();
  });

  // String literals, raw string literals, char literals, comments, numeric literals.
  expect_unsupported([&] { return expression<"\"free_ident_in_string (\"">(); });
  expect_unsupported([&] {
    return expression<"u8\"free_u8\" u\"free_u\" U\"free_U\" L\"free_L\"">();
  });
  expect_unsupported([&] {
    return expression<"R\"delim(free_ident_in_raw ( [ { ${not_a_hole} 1_km)delim\"">();
  });
  expect_unsupported([&] {
    return expression<"u8R\"(raw_u8)\" uR\"(raw_u)\" UR\"(raw_U)\" LR\"(raw_L)\"">();
  });
  expect_unsupported([&] { return expression<"'a' '\\'' u8'b' u'c' U'd' L'e'">(); });
  expect_unsupported([&] {
    return expression<"/* free_in_block_comment ( [ { */ 0 // free_in_line_comment (">();
  });
  expect_unsupported([&] {
    return expression<
        "0 + 42u + 42U + 42l + 42L + 42ll + 42LL + 42ul + 42ull + 42lu + 42llu + "
        "42z + 42Z + 42uz + 42zu + 1'000'000u + 0x1f + 0XDEAD'BEEFul + "
        "0b1010'0101u + 3.14 + 3.14f + 3.14F + 3.14l + 3.14L + .5f + 1.f + "
        "1e-5 + 1.5e+2f32 + 2.0f64 + 0x1.fp+3f">();
  });

  report(severity::note, "ok");
}
