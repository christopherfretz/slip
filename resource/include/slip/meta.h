// <slip/meta.h> -- layer L1 of the Slip transform API, version 0.
//
// A transform is a C++26 translation unit that includes this header and
// defines, in the global namespace,
//
//     consteval void transform();
//
// Slip compiles the transform once and evaluates `transform()` once for each
// subject translation unit. Every function below that is declared
// `consteval` asks the Slip host about that subject unit, or asks it to
// record something. Such a function may be evaluated only by `transform()`
// and what it calls: not in an initialiser at namespace scope, not in a
// `static_assert`, a template argument, an array bound, a `constexpr`
// variable's initialiser, an `if constexpr` condition or a constraint
// (spec/api.md §2.6).
//
// Normative text: spec/api.md. This file is the declaration of the names
// that specification defines; where they disagree the specification wins.

#ifndef SLIP_META_H
#define SLIP_META_H

#include <slip/__intrinsics.h>

#include <string>
#include <string_view>
#include <vector>

// Feature tests (spec/api.md §8.2). The value is the year and month of the
// last change to the feature's specification.
#define __slip_lib_meta 202611L           // values, entities, references, ranges
#define __slip_lib_meta_calls 202611L     // call expressions (provisional names)
#define __slip_lib_meta_code 202611L      // code values (provisional names)
#define __slip_lib_meta_edits 202611L     // replace, groups, reports, declared changes
#define __slip_lib_meta_scope_lookup 202611L  // lookup(info scope, identifier)
#define __slip_lib_meta_identifier 202611L    // identifier(name), a piece of code
#define __slip_lib_meta_fragments 202611L     // fragments: fixed_text and compile-time checks

namespace slip {
inline namespace v0 {

struct __access;

// ---------------------------------------------------------------------------
// Errors (spec/api.md §4).

// Why a query or an effect was refused. Open: later versions add values.
enum class errc : unsigned {
  invalid_handle = 1,    // a null, forged or foreign value where a live one is required
  wrong_kind = 2,        // a value of a sort the function does not accept
  invalid_argument = 3,  // text that is not what the function requires
  not_editable = 4,      // an edit to a range Slip may not edit
  unsupported = 5,       // well formed, and this version cannot answer it
  limit_exceeded = 6,    // more host-side objects than a run may make
};

// Thrown by every function below when it is misused. Absence is never an
// error: a query that finds nothing returns a null value or an empty
// sequence. Not derived from std::exception.
class error {
  errc __c;
  __l0::__u64 __n;
  constexpr error(errc __code, __l0::__u64 __ordinal) noexcept : __c(__code), __n(__ordinal) {}
  friend struct __access;

 public:
  constexpr errc code() const noexcept { return __c; }
  // What was wrong, for a person. The text is not specified.
  consteval std::string message() const;
};

// ---------------------------------------------------------------------------
// Values (spec/api.md §5).

// A piece of the subject translation unit: an entity, a declaration, a
// written reference to an entity, or an expression. Opaque. A
// default-constructed info is null and denotes nothing.
class info {
  __l0::__u64 __h = 0;
  constexpr explicit info(__l0::__u64 __handle) noexcept : __h(__handle) {}
  friend struct __access;

 public:
  constexpr info() noexcept = default;
  friend constexpr bool operator==(info, info) noexcept = default;
  constexpr explicit operator bool() const noexcept { return __h != 0; }
};

// A run of bytes of one source file, as the file is spelled. Opaque. A
// default-constructed range is null: "this has no place in a file that can
// be named as one range" (spec/api.md §5.4).
class range {
  unsigned __f = 0;
  unsigned __lo = 0;
  unsigned __hi = 0;
  friend struct __access;

 public:
  constexpr range() noexcept = default;
  friend constexpr bool operator==(range, range) noexcept = default;
  constexpr explicit operator bool() const noexcept { return __f != 0; }
};

// Replacement text under construction, held by the host. A
// default-constructed code is the empty text.
class code {
  __l0::__u64 __h = 0;
  constexpr explicit code(__l0::__u64 __handle) noexcept : __h(__handle) {}
  friend struct __access;

 public:
  constexpr code() noexcept = default;
};

// A set of edits that are applied together or not at all. A
// default-constructed group is "no group".
class group {
  __l0::__u64 __h = 0;
  constexpr explicit group(__l0::__u64 __handle) noexcept : __h(__handle) {}
  friend struct __access;

 public:
  constexpr group() noexcept = default;
  friend constexpr bool operator==(group, group) noexcept = default;
};

// ---------------------------------------------------------------------------
// Sorts and kinds (spec/api.md §6.2). False for a null info.

consteval bool is_entity(info);
consteval bool is_declaration(info);
consteval bool is_reference(info);
consteval bool is_expression(info);

consteval bool is_namespace(info __entity);
consteval bool is_type(info __entity);       // class, enumeration or alias
consteval bool is_function(info __entity);   // not a function template
consteval bool is_variable(info __entity);   // not a parameter
consteval bool is_template(info __entity);
consteval bool is_parameter(info __entity);

consteval bool is_definition(info __declaration);
consteval bool is_call(info __expression);

// ---------------------------------------------------------------------------
// Entities and declarations (spec/api.md §6.1, §6.3, §6.4).

// The entities declared with this qualified name in the subject unit, in
// unit order. Matching is by declared name, not by C++ name lookup: no
// using-declaration, using-directive or alias is followed. Empty if none.
consteval std::vector<info> lookup(std::string_view __qualified_name);

// The entities declared with this identifier as members of a scope (a
// namespace, a class, an enumeration), as lookup of the scope's qualified
// name and the identifier finds them; also for a scope with no qualified
// name (an unnamed namespace, a specialisation). Empty if none.
consteval std::vector<info> lookup(info __scope, std::string_view __identifier);

// The identifier an entity is declared with, or that a reference is written
// with. Empty for an entity with no identifier (an operator, a constructor,
// an unnamed entity).
consteval std::string identifier_of(info);

// A description for a person. The text is not specified and must not be
// parsed.
consteval std::string display_string_of(info);

// The entity whose scope an entity is a member of. Null for the global
// namespace.
consteval info parent_of(info __entity);

// The parameters of a function (an entity or one declaration of it), in
// order. PROVISIONAL for an entity (spec/api.md §8.4).
consteval std::vector<info> parameters_of(info __function);

// The declarations of an entity that are written in the subject unit, in
// unit order.
consteval std::vector<info> declarations_of(info __entity);

// The entity a declaration declares.
consteval info entity_of(info __declaration);

// ---------------------------------------------------------------------------
// References and ranges (spec/api.md §6.5, §6.6).

// The written references to an entity in the subject unit, in unit order.
// A reference to a specialisation of a template is a reference to the
// template.
consteval std::vector<info> references_to(info __entity);

// The entity a written reference denotes, after overload resolution.
consteval info referent_of(info __reference);

// The tokens of the name itself: of a declaration's own name, or of a
// reference without its qualifier. Null if they are not one range.
consteval range name_range_of(info __declaration_or_reference);

// Everything a reference or an expression is written with: for a reference
// its qualifier and its name; for an expression, its first token to its
// last. Null if that is not one range.
consteval range extent_of(info __reference_or_expression);

// The bytes of a range.
consteval std::string source_text_of(range);

// Whether Slip may edit this range. False for a null range.
consteval bool is_editable(range);

// ---------------------------------------------------------------------------
// Calls (spec/api.md §6.7). PROVISIONAL names: __slip_lib_meta_calls.

// The written call expressions whose callee is a name that denotes this
// function, or a specialisation of this function template; in unit order.
consteval std::vector<info> calls_to(info __function);

// The function a call calls, after overload resolution.
consteval info callee_of(info __call);

// The reference that names the callee of a call.
consteval info callee_reference_of(info __call);

// The argument expressions between the parentheses of a call, as written:
// no defaulted argument, no object expression.
consteval std::vector<info> arguments_as_written(info __call);

// ---------------------------------------------------------------------------
// Code values (spec/api.md §7.1). PROVISIONAL names: __slip_lib_meta_code.

// This literal text.
consteval code text(std::string_view);

// A name that denotes this entity at the place the code is put. Slip chooses
// the spelling, and verification checks that it denotes this entity.
consteval code spell(info __entity);

// One identifier, given as data (the new name of a rename): checked to be one
// identifier and recorded as a name, not as text.
consteval code identifier(std::string_view __name);

// The text of a range, with every edit that lies inside the range applied.
consteval code copy(range);

// copy(extent_of(x)).
consteval code copy(info __reference_or_expression);

// The pieces in order. A piece is a code, a range (copied) or anything
// convertible to std::string_view (literal text).
template <class... _Pieces>
consteval code cat(const _Pieces&... __pieces);

// ---------------------------------------------------------------------------
// Fragments (spec/api.md §7.8). PROVISIONAL names: __slip_lib_meta_fragments.

// Structural wrapper carrying a fragment's string literal as a non-type
// template parameter.
template <decltype(sizeof(0)) _N>
struct fixed_text {
  static_assert(_N > 0, "fixed_text requires a null-terminated string literal");
  char __data[_N]{};

  constexpr fixed_text(const char (&__s)[_N]) noexcept {
    for (decltype(sizeof(0)) __i = 0; __i < _N; ++__i) __data[__i] = __s[__i];
  }

  constexpr const char* data() const noexcept { return __data; }
  constexpr decltype(sizeof(0)) size() const noexcept { return _N - 1; }
  constexpr std::string_view view() const noexcept { return {__data, _N - 1}; }
};

template <decltype(sizeof(0)) _N>
fixed_text(const char (&)[_N]) -> fixed_text<_N>;

template <fixed_text _Text, class... _Fills>
consteval code expression(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code statement(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code declaration(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code type(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code declarator(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code specifier(const _Fills&... __fills);
template <fixed_text _Text, class... _Fills>
consteval code attribute(const _Fills&... __fills);

// ---------------------------------------------------------------------------
// Effects (spec/api.md §7.2 to §7.5). An effect records a request. Nothing a
// transform can query changes.

// Initialise with designated initialisers only: members are added over time.
struct edit_options {
  group atomic = {};           // apply all edits of the group, or none
  std::string_view note = {};  // shown beside the edit in reports
};

// A new, empty group.
consteval group new_group();

// Asks that the bytes of the range be replaced by the code.
consteval void replace(range, code, edit_options = {});

// Open: later versions add values.
enum class severity : unsigned {
  note = 0,    // information
  review = 1,  // a person should look at this place
  error = 2,   // the transform could not do its job here
};

consteval void report(severity, std::string_view __message);
consteval void report(info __where, severity, std::string_view __message);
consteval void report(range __where, severity, std::string_view __message);

// Declares that the meaning of the declaration enclosing this place is
// intended to change. Verification then does not compare it, and says so.
// The place is a reference or an expression with an extent; the
// declaration is in force only if an edit at that place is accepted. An
// entity or a declaration is refused (unsupported): version 0 has no
// declared change without a place.
consteval void expect_changed(info __reference_or_expression, std::string_view __why);

// Declares that this entity is intended to keep everything but its
// identifier. Verification then compares it under the new name.
consteval void expect_renamed(info __entity, std::string_view __new_identifier);

// ===========================================================================
// Implementation. Nothing below is part of the contract.

struct __access {
  static constexpr info __info(__l0::__u64 __h) noexcept { return info(__h); }
  static constexpr code __code(__l0::__u64 __h) noexcept { return code(__h); }
  static constexpr group __group(__l0::__u64 __h) noexcept { return group(__h); }
  static constexpr range __range(__l0::__u64 __file, __l0::__u64 __span) noexcept {
    range __r;
    __r.__f = static_cast<unsigned>(__file);
    __r.__lo = static_cast<unsigned>(__span >> 32);
    __r.__hi = static_cast<unsigned>(__span & 0xffffffffull);
    return __r;
  }
  static constexpr __l0::__u64 __raw(info __i) noexcept { return __i.__h; }
  static constexpr __l0::__u64 __raw(code __c) noexcept { return __c.__h; }
  static constexpr __l0::__u64 __raw(group __g) noexcept { return __g.__h; }
  static constexpr __l0::__u64 __file(range __r) noexcept { return __r.__f; }
  static constexpr __l0::__u64 __span(range __r) noexcept {
    return (static_cast<__l0::__u64>(__r.__lo) << 32) | __r.__hi;
  }
  static constexpr __l0::__u64 __ordinal(const error& __e) noexcept { return __e.__n; }
  // The result word of a call that did not fail; throws for one that did.
  static constexpr __l0::__u64 __ok(__l0::__u64 __r) {
    if (__l0::__status(__r) != 0)
      throw error(static_cast<errc>(__l0::__status(__r)), __l0::__value(__r));
    return __r;
  }
};

namespace __impl {

using __l0::__u64;

// A call with integer arguments and optional text, result convention V.
consteval __u64 __v(unsigned __op, const __u64* __in, unsigned __n_in,
                    std::string_view __bin = {}) {
  return __l0::__value(__access::__ok(
      __l0::__call(__op, __in, __n_in, __bin.data(), static_cast<unsigned>(__bin.size()),
                   nullptr, 0, nullptr, 0)));
}

consteval __u64 __v1(unsigned __op, __u64 __a, std::string_view __bin = {}) {
  __u64 __in[1] = {__a};
  return __v(__op, __in, 1, __bin);
}

// Result convention B, integers: a sequence of info.
consteval std::vector<info> __infos(unsigned __op, const __u64* __in, unsigned __n_in,
                                    std::string_view __bin = {}) {
  const unsigned __n_bin = static_cast<unsigned>(__bin.size());
  __u64 __small[16];
  __u64 __r = __access::__ok(
      __l0::__call(__op, __in, __n_in, __bin.data(), __n_bin, __small, 16, nullptr, 0));
  const unsigned __n = __l0::__n_ints(__r);
  std::vector<info> __result;
  __result.reserve(__n);
  if (__n <= 16) {
    for (unsigned __i = 0; __i != __n; ++__i) __result.push_back(__access::__info(__small[__i]));
    return __result;
  }
  std::vector<__u64> __big(__n);
  __access::__ok(
      __l0::__call(__op, __in, __n_in, __bin.data(), __n_bin, __big.data(), __n, nullptr, 0));
  for (unsigned __i = 0; __i != __n; ++__i) __result.push_back(__access::__info(__big[__i]));
  return __result;
}

consteval std::vector<info> __infos1(unsigned __op, info __a) {
  __u64 __in[1] = {__access::__raw(__a)};
  return __infos(__op, __in, 1);
}

// Result convention B, bytes: text.
consteval std::string __string(unsigned __op, const __u64* __in, unsigned __n_in) {
  char __small[64];
  __u64 __r = __access::__ok(
      __l0::__call(__op, __in, __n_in, nullptr, 0, nullptr, 0, __small, 64));
  const unsigned __n = __l0::__n_bytes(__r);
  if (__n <= 64) return std::string(__small, __n);
  std::string __result(__n, '\0');
  __access::__ok(
      __l0::__call(__op, __in, __n_in, nullptr, 0, nullptr, 0, __result.data(), __n));
  return __result;
}

// Result convention B, two integers or none: a range.
consteval range __range1(unsigned __op, info __a) {
  __u64 __in[1] = {__access::__raw(__a)};
  __u64 __out[2];
  __u64 __r =
      __access::__ok(__l0::__call(__op, __in, 1, nullptr, 0, __out, 2, nullptr, 0));
  if (__l0::__n_ints(__r) != 2) return range();
  return __access::__range(__out[0], __out[1]);
}

consteval __u64 __kind(info __i) {
  if (!__i) return 0;
  return __v1(__l0::__op_kind, __access::__raw(__i));
}

consteval info __info1(unsigned __op, info __a) {
  return __access::__info(__v1(__op, __access::__raw(__a)));
}

consteval code __piece(code __c) { return __c; }
consteval code __piece(range __r) { return copy(__r); }
consteval code __piece(std::string_view __s) { return text(__s); }

// ---------------------------------------------------------------------------
// Fragments: compile-time lexer and checks (spec/api.md §7.8).

using __sz = decltype(sizeof(0));

template <class _T>
struct __strip_cvref {
  using __type = _T;
};
template <class _T>
struct __strip_cvref<const _T> {
  using __type = typename __strip_cvref<_T>::__type;
};
template <class _T>
struct __strip_cvref<volatile _T> {
  using __type = typename __strip_cvref<_T>::__type;
};
template <class _T>
struct __strip_cvref<_T&> {
  using __type = typename __strip_cvref<_T>::__type;
};
template <class _T>
struct __strip_cvref<_T&&> {
  using __type = typename __strip_cvref<_T>::__type;
};
template <class _T>
using __strip_cvref_t = typename __strip_cvref<_T>::__type;

template <class _A, class _B>
inline constexpr bool __is_same_v = false;
template <class _A>
inline constexpr bool __is_same_v<_A, _A> = true;

template <class _T>
inline constexpr bool __is_code_v = __is_same_v<__strip_cvref_t<_T>, code>;

template <class _T>
concept __code_member_range = requires(const _T& __r) {
  __r.begin();
  __r.end();
  requires __is_code_v<decltype(*__r.begin())>;
};

template <class _T>
inline constexpr bool __is_code_array_v = false;
template <__sz _N>
inline constexpr bool __is_code_array_v<code[_N]> = true;
template <__sz _N>
inline constexpr bool __is_code_array_v<const code[_N]> = true;

template <class _T>
inline constexpr bool __is_code_list_v =
    !__is_code_v<_T> &&
    (__code_member_range<__strip_cvref_t<_T>> || __is_code_array_v<__strip_cvref_t<_T>>);

enum class __frag_kind : unsigned {
  __k_expression = 0,
  __k_statement = 1,
  __k_declaration = 2,
  __k_type = 3,
  __k_declarator = 4,
  __k_specifier = 5,
  __k_attribute = 6,
};

enum class __hole_kind : unsigned char {
  __expression = 0,
  __type,
  __namespace,
  __template,
  __template_arguments,
  __member,
  __name,
  __statement,
  __statements,
  __declaration,
  __declarations,
  __arguments,
  __invalid,
};

struct __hole_kind_entry {
  std::string_view __name;
  __hole_kind __kind;
  bool __is_list;
};

// Sorted by ASCII byte order for binary search.
inline constexpr __hole_kind_entry __hole_kinds[12] = {
    {"arguments", __hole_kind::__arguments, true},
    {"declaration", __hole_kind::__declaration, false},
    {"declarations", __hole_kind::__declarations, true},
    {"expression", __hole_kind::__expression, false},
    {"member", __hole_kind::__member, false},
    {"name", __hole_kind::__name, false},
    {"namespace", __hole_kind::__namespace, false},
    {"statement", __hole_kind::__statement, false},
    {"statements", __hole_kind::__statements, true},
    {"template", __hole_kind::__template, false},
    {"template_arguments", __hole_kind::__template_arguments, true},
    {"type", __hole_kind::__type, false},
};

// C++26 keywords and alternative tokens, sorted by ASCII byte order.
inline constexpr std::string_view __cpp26_keywords[93] = {
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "char16_t",
    "char32_t",
    "char8_t",
    "class",
    "co_await",
    "co_return",
    "co_yield",
    "compl",
    "concept",
    "const",
    "const_cast",
    "consteval",
    "constexpr",
    "constinit",
    "continue",
    "contract_assert",
    "decltype",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "requires",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    "xor",
    "xor_eq",
};

constexpr int __cmp_sv(std::string_view __a, std::string_view __b) noexcept {
  const __sz __n = __a.size() < __b.size() ? __a.size() : __b.size();
  for (__sz __i = 0; __i < __n; ++__i) {
    unsigned char __ca = static_cast<unsigned char>(__a[__i]);
    unsigned char __cb = static_cast<unsigned char>(__b[__i]);
    if (__ca < __cb) return -1;
    if (__ca > __cb) return 1;
  }
  if (__a.size() < __b.size()) return -1;
  if (__a.size() > __b.size()) return 1;
  return 0;
}

template <__sz _N>
constexpr bool __sv_table_sorted(const std::string_view (&__t)[_N]) noexcept {
  for (__sz __i = 1; __i < _N; ++__i)
    if (__cmp_sv(__t[__i - 1], __t[__i]) >= 0) return false;
  return true;
}

static_assert(__sv_table_sorted(__cpp26_keywords),
              "slip internal error: __cpp26_keywords must be sorted");

constexpr bool __is_cpp26_keyword(std::string_view __w) noexcept {
  __sz __lo = 0;
  __sz __hi = sizeof(__cpp26_keywords) / sizeof(__cpp26_keywords[0]);
  while (__lo < __hi) {
    __sz __mid = __lo + (__hi - __lo) / 2;
    int __c = __cmp_sv(__cpp26_keywords[__mid], __w);
    if (__c == 0) return true;
    if (__c < 0)
      __lo = __mid + 1;
    else
      __hi = __mid;
  }
  return false;
}

constexpr bool __is_contextual_keyword(std::string_view __w) noexcept {
  return __w == "final" || __w == "import" || __w == "module" || __w == "override";
}

constexpr __hole_kind_entry __lookup_hole_kind(std::string_view __w) noexcept {
  __sz __lo = 0;
  __sz __hi = sizeof(__hole_kinds) / sizeof(__hole_kinds[0]);
  while (__lo < __hi) {
    __sz __mid = __lo + (__hi - __lo) / 2;
    int __c = __cmp_sv(__hole_kinds[__mid].__name, __w);
    if (__c == 0) return __hole_kinds[__mid];
    if (__c < 0)
      __lo = __mid + 1;
    else
      __hi = __mid;
  }
  return {{}, __hole_kind::__invalid, false};
}

constexpr bool __is_digit(char __c) noexcept { return __c >= '0' && __c <= '9'; }
constexpr bool __is_hex(char __c) noexcept {
  return __is_digit(__c) || (__c >= 'a' && __c <= 'f') || (__c >= 'A' && __c <= 'F');
}
constexpr bool __is_ascii_ident_start(char __c) noexcept {
  return (__c >= 'a' && __c <= 'z') || (__c >= 'A' && __c <= 'Z') || __c == '_';
}
constexpr bool __is_ascii_ident_cont(char __c) noexcept {
  return __is_ascii_ident_start(__c) || __is_digit(__c);
}
constexpr bool __is_ident_start(char __c) noexcept {
  return __is_ascii_ident_start(__c) || static_cast<unsigned char>(__c) >= 0x80;
}
constexpr bool __is_ident_cont(char __c) noexcept {
  return __is_ascii_ident_cont(__c) || static_cast<unsigned char>(__c) >= 0x80;
}
constexpr bool __is_space(char __c) noexcept {
  return __c == ' ' || __c == '\t' || __c == '\n' || __c == '\r' || __c == '\v' || __c == '\f';
}

constexpr bool __is_valid_int_suffix(std::string_view __s) noexcept {
  if (__s.size() == 1) {
    char __c = __s[0];
    return __c == 'u' || __c == 'U' || __c == 'l' || __c == 'L' || __c == 'z' || __c == 'Z';
  }
  if (__s.size() == 2) {
    char __a = __s[0], __b = __s[1];
    if ((__a == 'l' && __b == 'l') || (__a == 'L' && __b == 'L')) return true;
    bool __au = __a == 'u' || __a == 'U';
    bool __bu = __b == 'u' || __b == 'U';
    bool __al = __a == 'l' || __a == 'L' || __a == 'z' || __a == 'Z';
    bool __bl = __b == 'l' || __b == 'L' || __b == 'z' || __b == 'Z';
    return (__au && __bl) || (__al && __bu);
  }
  if (__s.size() == 3) {
    char __a = __s[0], __b = __s[1], __c = __s[2];
    if ((__a == 'u' || __a == 'U') &&
        ((__b == 'l' && __c == 'l') || (__b == 'L' && __c == 'L'))) {
      return true;
    }
    if (((__a == 'l' && __b == 'l') || (__a == 'L' && __b == 'L')) &&
        (__c == 'u' || __c == 'U')) {
      return true;
    }
  }
  return false;
}

constexpr bool __is_valid_float_suffix(std::string_view __s) noexcept {
  return __s == "f" || __s == "F" || __s == "l" || __s == "L" || __s == "f16" || __s == "F16" ||
         __s == "f32" || __s == "F32" || __s == "f64" || __s == "F64" || __s == "f128" ||
         __s == "F128" || __s == "bf16" || __s == "BF16";
}

constexpr __sz __skip_ws_comments(std::string_view __s, __sz __i) noexcept {
  const __sz __n = __s.size();
  while (__i < __n) {
    if (__is_space(__s[__i])) {
      ++__i;
    } else if (__i + 1 < __n && __s[__i] == '/' && __s[__i + 1] == '/') {
      __i += 2;
      while (__i < __n && __s[__i] != '\n') ++__i;
    } else if (__i + 1 < __n && __s[__i] == '/' && __s[__i + 1] == '*') {
      __i += 2;
      while (__i + 1 < __n && !(__s[__i] == '*' && __s[__i + 1] == '/')) ++__i;
      if (__i + 1 < __n)
        __i += 2;
      else
        return __n;
    } else {
      break;
    }
  }
  return __i;
}

struct __frag_err {
  bool __ok = true;
  std::string_view __key = {};
  std::string_view __detail = {};
  __sz __offset = 0;
  __sz __expected = 0;
  __sz __got = 0;
  bool __has_counts = false;
};

struct __frag_hole {
  __sz __name_off = 0;
  __sz __name_len = 0;
  __sz __off = 0;
  __hole_kind __kind = __hole_kind::__expression;
  bool __is_list = false;
};

struct __bracket_frame {
  char __ch = 0;  // '(', '[', '{', or 'A' for '[['
  __sz __off = 0;
};

enum class __dot_state : unsigned char { __none = 0, __dot, __arrow };
enum class __prev_tok : unsigned char { __none = 0, __lbrace_or_comma, __scope, __other };

constexpr __frag_err __fail(std::string_view __key, __sz __off,
                            std::string_view __detail) noexcept {
  __frag_err __e;
  __e.__ok = false;
  __e.__key = __key;
  __e.__detail = __detail;
  __e.__offset = __off;
  return __e;
}

constexpr __frag_err __lex_and_check(__frag_kind __fk, std::string_view __s,
                                     const bool* __fill_is_code, const bool* __fill_is_list,
                                     __sz __n_fills) noexcept {
  constexpr __sz __max_holes = 256;
  constexpr __sz __max_depth = 256;
  __frag_hole __holes[__max_holes]{};
  __sz __n_holes = 0;
  __bracket_frame __stack[__max_depth]{};
  __sz __depth = 0;

  __dot_state __after_dot = __dot_state::__none;
  bool __dot_designator_ctx = false;
  __prev_tok __prev = __prev_tok::__none;

  const __sz __n = __s.size();
  __sz __i = 0;

  while (__i < __n) {
    char __c = __s[__i];

    // 1. Whitespace.
    if (__is_space(__c)) {
      ++__i;
      continue;
    }

    // 2. Comments (not lexed).
    if (__c == '/' && __i + 1 < __n && __s[__i + 1] == '/') {
      __i += 2;
      while (__i < __n && __s[__i] != '\n') ++__i;
      continue;
    }
    if (__c == '/' && __i + 1 < __n && __s[__i + 1] == '*') {
      const __sz __start = __i;
      __i += 2;
      bool __closed = false;
      while (__i + 1 < __n) {
        if (__s[__i] == '*' && __s[__i + 1] == '/') {
          __i += 2;
          __closed = true;
          break;
        }
        ++__i;
      }
      if (!__closed) return __fail("unterminated", __start, "unterminated block comment");
      continue;
    }

    // 3. Raw string literals: [u8|u|U|L]R"delim(...)delim" (contents not lexed).
    __sz __raw_prefix = 0;
    if (__i + 3 < __n && __s[__i] == 'u' && __s[__i + 1] == '8' && __s[__i + 2] == 'R' &&
        __s[__i + 3] == '"') {
      __raw_prefix = 4;
    } else if (__i + 2 < __n && (__s[__i] == 'u' || __s[__i] == 'U' || __s[__i] == 'L') &&
               __s[__i + 1] == 'R' && __s[__i + 2] == '"') {
      __raw_prefix = 3;
    } else if (__i + 1 < __n && __s[__i] == 'R' && __s[__i + 1] == '"') {
      __raw_prefix = 2;
    }
    if (__raw_prefix != 0) {
      const __sz __start = __i;
      __i += __raw_prefix;
      const __sz __delim_start = __i;
      while (__i < __n && __s[__i] != '(') {
        char __dc = __s[__i];
        if (__is_space(__dc) || __dc == ')' || __dc == '\\' || (__i - __delim_start) >= 16) {
          return __fail("unterminated", __start, "malformed raw string literal delimiter");
        }
        ++__i;
      }
      if (__i >= __n) return __fail("unterminated", __start, "unterminated raw string literal");
      const __sz __delim_len = __i - __delim_start;
      const std::string_view __delim = __s.substr(__delim_start, __delim_len);
      ++__i;  // skip '('
      bool __closed = false;
      while (__i < __n) {
        if (__s[__i] == ')' && __i + 1 + __delim_len < __n &&
            __s[__i + 1 + __delim_len] == '"' &&
            __s.substr(__i + 1, __delim_len) == __delim) {
          __i += 2 + __delim_len;
          __closed = true;
          break;
        }
        ++__i;
      }
      if (!__closed) return __fail("unterminated", __start, "unterminated raw string literal");
      if (__i < __n && __is_ident_start(__s[__i])) {
        return __fail("udl-suffix", __i, "user-defined literal suffix on raw string literal");
      }
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    // 4. Ordinary string and character literals: [u8|u|U|L]"..." or '...' (not lexed).
    __sz __str_prefix = 0;
    char __quote = 0;
    if (__i + 2 < __n && __s[__i] == 'u' && __s[__i + 1] == '8' &&
        (__s[__i + 2] == '"' || __s[__i + 2] == '\'')) {
      __str_prefix = 3;
      __quote = __s[__i + 2];
    } else if (__i + 1 < __n && (__s[__i] == 'u' || __s[__i] == 'U' || __s[__i] == 'L') &&
               (__s[__i + 1] == '"' || __s[__i + 1] == '\'')) {
      __str_prefix = 2;
      __quote = __s[__i + 1];
    } else if (__c == '"' || __c == '\'') {
      __str_prefix = 1;
      __quote = __c;
    }
    if (__str_prefix != 0) {
      const __sz __start = __i;
      __i += __str_prefix;
      bool __closed = false;
      while (__i < __n) {
        char __sc = __s[__i];
        if (__sc == '\\') {
          if (__i + 1 >= __n) break;
          __i += 2;
          continue;
        }
        if (__sc == '\n' || __sc == '\r') break;
        if (__sc == __quote) {
          ++__i;
          __closed = true;
          break;
        }
        ++__i;
      }
      if (!__closed) {
        return __fail("unterminated", __start,
                      __quote == '"' ? "unterminated string literal"
                                     : "unterminated character literal");
      }
      if (__i < __n && __is_ident_start(__s[__i])) {
        return __fail("udl-suffix", __i,
                      __quote == '"' ? "user-defined literal suffix on string literal"
                                     : "user-defined literal suffix on character literal");
      }
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    // 5. Numeric literals (with standard integer/float suffixes; reject UDL suffixes).
    if (__is_digit(__c) || (__c == '.' && __i + 1 < __n && __is_digit(__s[__i + 1]))) {
      bool __is_float = false;
      if (__c == '0' && __i + 1 < __n && (__s[__i + 1] == 'x' || __s[__i + 1] == 'X')) {
        __i += 2;
        while (__i < __n) {
          if (__is_hex(__s[__i])) {
            ++__i;
          } else if (__s[__i] == '\'' && __i + 1 < __n && __is_hex(__s[__i + 1])) {
            __i += 2;
          } else {
            break;
          }
        }
        if (__i < __n && __s[__i] == '.') {
          __is_float = true;
          ++__i;
          while (__i < __n) {
            if (__is_hex(__s[__i])) {
              ++__i;
            } else if (__s[__i] == '\'' && __i + 1 < __n && __is_hex(__s[__i + 1])) {
              __i += 2;
            } else {
              break;
            }
          }
        }
        if (__i < __n && (__s[__i] == 'p' || __s[__i] == 'P')) {
          __is_float = true;
          ++__i;
          if (__i < __n && (__s[__i] == '+' || __s[__i] == '-')) ++__i;
          while (__i < __n) {
            if (__is_digit(__s[__i])) {
              ++__i;
            } else if (__s[__i] == '\'' && __i + 1 < __n && __is_digit(__s[__i + 1])) {
              __i += 2;
            } else {
              break;
            }
          }
        }
      } else if (__c == '0' && __i + 1 < __n && (__s[__i + 1] == 'b' || __s[__i + 1] == 'B')) {
        __i += 2;
        while (__i < __n) {
          if (__s[__i] == '0' || __s[__i] == '1') {
            ++__i;
          } else if (__s[__i] == '\'' && __i + 1 < __n &&
                     (__s[__i + 1] == '0' || __s[__i + 1] == '1')) {
            __i += 2;
          } else {
            break;
          }
        }
      } else {
        if (__c == '.') {
          __is_float = true;
          ++__i;
        }
        while (__i < __n) {
          if (__is_digit(__s[__i])) {
            ++__i;
          } else if (__s[__i] == '\'' && __i + 1 < __n && __is_digit(__s[__i + 1])) {
            __i += 2;
          } else {
            break;
          }
        }
        if (!__is_float && __i < __n && __s[__i] == '.') {
          __is_float = true;
          ++__i;
          while (__i < __n) {
            if (__is_digit(__s[__i])) {
              ++__i;
            } else if (__s[__i] == '\'' && __i + 1 < __n && __is_digit(__s[__i + 1])) {
              __i += 2;
            } else {
              break;
            }
          }
        }
        if (__i < __n && (__s[__i] == 'e' || __s[__i] == 'E')) {
          __is_float = true;
          ++__i;
          if (__i < __n && (__s[__i] == '+' || __s[__i] == '-')) ++__i;
          while (__i < __n) {
            if (__is_digit(__s[__i])) {
              ++__i;
            } else if (__s[__i] == '\'' && __i + 1 < __n && __is_digit(__s[__i + 1])) {
              __i += 2;
            } else {
              break;
            }
          }
        }
      }
      const __sz __suf_start = __i;
      while (__i < __n && __is_ident_cont(__s[__i])) ++__i;
      if (__i > __suf_start) {
        const std::string_view __suf = __s.substr(__suf_start, __i - __suf_start);
        const bool __valid =
            __is_float ? __is_valid_float_suffix(__suf) : __is_valid_int_suffix(__suf);
        if (!__valid) {
          return __fail("udl-suffix", __suf_start,
                        "user-defined literal suffix is not allowed in a fragment");
        }
      }
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    // 6. Holes: ${name} or ${name:kind}.
    if (__c == '$') {
      const __sz __hole_off = __i;
      if (__i + 1 >= __n || __s[__i + 1] != '{') {
        return __fail("bad-hole", __hole_off, "expected '{' after '$' to start a hole");
      }
      __i += 2;
      const __sz __name_start = __i;
      if (__i >= __n || !__is_ascii_ident_start(__s[__i])) {
        return __fail("bad-hole", __hole_off, "expected identifier for hole name");
      }
      while (__i < __n && __is_ascii_ident_cont(__s[__i])) ++__i;
      const __sz __name_len = __i - __name_start;
      const std::string_view __hname = __s.substr(__name_start, __name_len);

      __hole_kind __hk = __hole_kind::__expression;
      bool __hlist = false;
      bool __explicit_kind = false;
      __sz __kind_off = __i;
      if (__i < __n && __s[__i] == ':') {
        __explicit_kind = true;
        ++__i;
        __kind_off = __i;
        while (__i < __n && __is_ascii_ident_cont(__s[__i])) ++__i;
        const std::string_view __kstr = __s.substr(__kind_off, __i - __kind_off);
        const __hole_kind_entry __ke = __lookup_hole_kind(__kstr);
        if (__ke.__kind == __hole_kind::__invalid) {
          return __fail("bad-kind", __kind_off, "unknown hole kind");
        }
        __hk = __ke.__kind;
        __hlist = __ke.__is_list;
      }
      if (__i >= __n || __s[__i] != '}') {
        return __fail("bad-hole", __hole_off, "unterminated or malformed hole; expected '}'");
      }
      ++__i;

      // Record distinct hole or check kind consistency on repeat.
      bool __found = false;
      for (__sz __h = 0; __h < __n_holes; ++__h) {
        if (__s.substr(__holes[__h].__name_off, __holes[__h].__name_len) == __hname) {
          if (__explicit_kind && __holes[__h].__kind != __hk) {
            return __fail("bad-kind", __kind_off,
                          "repeated hole name specifies a different kind");
          }
          __hk = __holes[__h].__kind;
          __hlist = __holes[__h].__is_list;
          __found = true;
          break;
        }
      }
      if (!__found) {
        if (__n_holes >= __max_holes) {
          return __fail("bad-hole", __hole_off, "too many distinct holes in fragment");
        }
        __holes[__n_holes++] = {__name_start, __name_len, __hole_off, __hk, __hlist};
      }

      // Check hole after '.' or '->'.
      if (__after_dot != __dot_state::__none) {
        bool __ok_after_dot = (__hk == __hole_kind::__member);
        if (!__ok_after_dot &&
            (__hk == __hole_kind::__type || __hk == __hole_kind::__template ||
             __hk == __hole_kind::__namespace)) {
          const __sz __next = __skip_ws_comments(__s, __i);
          if ((__next + 1 < __n && __s[__next] == ':' && __s[__next + 1] == ':') ||
              (__next < __n && __s[__next] == '<')) {
            __ok_after_dot = true;
          }
        }
        if (!__ok_after_dot) {
          if (__dot_designator_ctx) {
            return __fail("designator", __hole_off,
                          "designator hole must have kind 'member'");
          }
          return __fail("member-after-dot", __hole_off,
                        "hole after '.' or '->' must have kind 'member'");
        }
      }

      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    // 7. Identifiers, keywords, contextual keywords, attribute names.
    if (__is_ident_start(__c)) {
      const __sz __id_off = __i;
      while (__i < __n && __is_ident_cont(__s[__i])) ++__i;
      const std::string_view __id = __s.substr(__id_off, __i - __id_off);

      if (__after_dot != __dot_state::__none) {
        if (__id == "template") {
          // Keep __after_dot active for the member name following 'template'.
          __prev = __prev_tok::__other;
          continue;
        }
        if (__id == "operator") {
          __after_dot = __dot_state::__none;
          __prev = __prev_tok::__other;
          continue;
        }
        if (__after_dot == __dot_state::__dot) {
          const __sz __next = __skip_ws_comments(__s, __i);
          const bool __next_assign =
              __next < __n &&
              ((__s[__next] == '=' && (__next + 1 >= __n || __s[__next + 1] != '=')) ||
               __s[__next] == '{');
          if (__dot_designator_ctx || (__prev == __prev_tok::__none && __next_assign)) {
            return __fail("designator", __id_off,
                          "designator identifier is not allowed; use a ':member' hole");
          }
        }
        return __fail("member-after-dot", __id_off,
                      "identifier after '.' or '->' is not allowed; use a ':member' hole");
      }

      const bool __in_attr_name =
          (__depth > 0 && __stack[__depth - 1].__ch == 'A') ||
          (__depth == 0 && __fk == __frag_kind::__k_attribute);

      if (__in_attr_name) {
        __prev = __prev_tok::__other;
        continue;
      }

      if (__is_cpp26_keyword(__id)) {
        __prev = __prev_tok::__other;
        continue;
      }

      if (__prev != __prev_tok::__scope && __is_contextual_keyword(__id)) {
        __prev = __prev_tok::__other;
        continue;
      }

      return __fail("free-identifier", __id_off,
                    "free identifier is not allowed in a fragment; pass names through a hole");
    }

    // 8. Attribute specifier brackets '[[' and ']]', and regular brackets '()', '[]', '{}'.
    if (__c == '[' && __i + 1 < __n && __s[__i + 1] == '[' &&
        !(__depth > 0 && __stack[__depth - 1].__ch == 'A')) {
      if (__depth >= __max_depth) {
        return __fail("unbalanced", __i, "bracket nesting exceeds maximum depth");
      }
      __stack[__depth++] = {'A', __i};
      __i += 2;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }
    if (__c == ']' && __depth > 0 && __stack[__depth - 1].__ch == 'A') {
      if (__i + 1 < __n && __s[__i + 1] == ']') {
        --__depth;
        __i += 2;
        __after_dot = __dot_state::__none;
        __prev = __prev_tok::__other;
        continue;
      }
      return __fail("unbalanced", __i, "expected ']]' to close attribute specifier");
    }
    if (__c == '(' || __c == '[' || __c == '{') {
      if (__depth >= __max_depth) {
        return __fail("unbalanced", __i, "bracket nesting exceeds maximum depth");
      }
      __stack[__depth++] = {__c, __i};
      ++__i;
      __after_dot = __dot_state::__none;
      __prev = (__c == '{') ? __prev_tok::__lbrace_or_comma : __prev_tok::__other;
      continue;
    }
    if (__c == ')' || __c == ']' || __c == '}') {
      const char __want = (__c == ')') ? '(' : (__c == ']') ? '[' : '{';
      if (__depth == 0 || __stack[__depth - 1].__ch != __want) {
        return __fail("unbalanced", __i, "unmatched closing bracket");
      }
      --__depth;
      ++__i;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    // 9. Punctuators (maximal munch for '...', '.*', '->*', '->', '::', '~', etc.).
    if (__c == '.') {
      if (__i + 2 < __n && __s[__i + 1] == '.' && __s[__i + 2] == '.') {
        __i += 3;
        __after_dot = __dot_state::__none;
        __prev = __prev_tok::__other;
        continue;
      }
      if (__i + 1 < __n && __s[__i + 1] == '*') {
        __i += 2;
        __after_dot = __dot_state::__none;
        __prev = __prev_tok::__other;
        continue;
      }
      __dot_designator_ctx = (__prev == __prev_tok::__lbrace_or_comma);
      __after_dot = __dot_state::__dot;
      // Preserve __prev == __none so standalone ".x = 1" is recognised as a designator.
      if (__prev != __prev_tok::__none) __prev = __prev_tok::__other;
      ++__i;
      continue;
    }
    if (__c == '-' && __i + 1 < __n && __s[__i + 1] == '>') {
      if (__i + 2 < __n && __s[__i + 2] == '*') {
        __i += 3;
        __after_dot = __dot_state::__none;
        __prev = __prev_tok::__other;
        continue;
      }
      __dot_designator_ctx = false;
      __after_dot = __dot_state::__arrow;
      __prev = __prev_tok::__other;
      __i += 2;
      continue;
    }
    if (__c == ':' && __i + 1 < __n && __s[__i + 1] == ':') {
      __i += 2;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__scope;
      continue;
    }
    if (__c == '~') {
      // Destructor '~${T:type}' (standalone or after '.'/'->') or bitwise NOT.
      ++__i;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }
    if (__c == ',') {
      ++__i;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__lbrace_or_comma;
      continue;
    }

    // Remaining valid single/multi-character C++ punctuators.
    if (__c == ';' || __c == ':' || __c == '?' || __c == '+' || __c == '-' || __c == '*' ||
        __c == '/' || __c == '%' || __c == '^' || __c == '&' || __c == '|' || __c == '!' ||
        __c == '=' || __c == '<' || __c == '>') {
      ++__i;
      __after_dot = __dot_state::__none;
      __prev = __prev_tok::__other;
      continue;
    }

    return __fail("bad-token", __i, "unexpected character in fragment");
  }

  // 10. Check for unclosed brackets.
  if (__depth != 0) {
    return __fail("unbalanced", __stack[__depth - 1].__off, "unclosed opening bracket");
  }

  // 11. Check hole count equals fill count.
  if (__n_holes != __n_fills) {
    __frag_err __e = __fail("hole-count",
                            __n_holes > __n_fills ? __holes[__n_fills].__off : __n,
                            "number of distinct holes does not match number of fills");
    __e.__expected = __n_holes;
    __e.__got = __n_fills;
    __e.__has_counts = true;
    return __e;
  }

  // 12. Check each fill's type and list-vs-single matching.
  for (__sz __h = 0; __h < __n_holes; ++__h) {
    if (!__fill_is_code[__h] && !__fill_is_list[__h]) {
      return __fail("fill-type", __holes[__h].__off,
                    "fill must be slip::code or a sequence of slip::code");
    }
    if (__holes[__h].__is_list && !__fill_is_list[__h]) {
      return __fail("list-fill", __holes[__h].__off,
                    "list hole requires a sequence of slip::code");
    }
    if (!__holes[__h].__is_list && __fill_is_list[__h]) {
      return __fail("list-fill", __holes[__h].__off,
                    "non-list hole cannot be filled by a sequence of slip::code");
    }
  }

  return {};
}

template <__frag_kind _Kind, class... _Fills>
constexpr __frag_err __validate_fragment(std::string_view __s) noexcept {
  constexpr bool __is_c[sizeof...(_Fills) + 1] = {__is_code_v<_Fills>..., false};
  constexpr bool __is_l[sizeof...(_Fills) + 1] = {__is_code_list_v<_Fills>..., false};
  return __lex_and_check(_Kind, __s, __is_c, __is_l, sizeof...(_Fills));
}

struct __diag_buf {
  char __buf[512]{};
  __sz __len = 0;

  constexpr void __push(char __c) noexcept {
    if (__len < sizeof(__buf)) __buf[__len++] = __c;
  }
  constexpr void __append(std::string_view __sv) noexcept {
    for (__sz __i = 0; __i < __sv.size(); ++__i) __push(__sv[__i]);
  }
  constexpr void __append_num(__sz __v) noexcept {
    char __tmp[24]{};
    __sz __n = 0;
    if (__v == 0) {
      __push('0');
      return;
    }
    while (__v > 0 && __n < sizeof(__tmp)) {
      __tmp[__n++] = static_cast<char>('0' + (__v % 10));
      __v /= 10;
    }
    while (__n > 0) __push(__tmp[--__n]);
  }
  constexpr void __append_quoted(std::string_view __sv) noexcept {
    constexpr __sz __limit = 64;
    const __sz __take = __sv.size() < __limit ? __sv.size() : __limit;
    __push('"');
    for (__sz __i = 0; __i < __take; ++__i) {
      char __c = __sv[__i];
      if (__c == '"' || __c == '\\') {
        __push('\\');
        __push(__c);
      } else if (__c == '\n') {
        __append("\\n");
      } else if (__c == '\r') {
        __append("\\r");
      } else if (__c == '\t') {
        __append("\\t");
      } else if (static_cast<unsigned char>(__c) >= 0x20 &&
                 static_cast<unsigned char>(__c) <= 0x7e) {
        __push(__c);
      } else {
        __push('?');
      }
    }
    if (__sv.size() > __limit) __append("...");
    __push('"');
  }

  constexpr const char* data() const noexcept { return __buf; }
  constexpr __sz size() const noexcept { return __len; }
};

template <__frag_kind _Kind, fixed_text _Text, class... _Fills>
constexpr __diag_buf __format_frag_diag() noexcept {
  constexpr __frag_err __e = __validate_fragment<_Kind, _Fills...>(_Text.view());
  __diag_buf __d;
  __d.__append("slip-fragment[");
  __d.__append(__e.__key);
  __d.__append("] at byte ");
  __d.__append_num(__e.__offset);
  __d.__append(" in ");
  __d.__append_quoted(_Text.view());
  __d.__append(": ");
  __d.__append(__e.__detail);
  if (__e.__has_counts) {
    __d.__append(" (expected ");
    __d.__append_num(__e.__expected);
    __d.__append(", got ");
    __d.__append_num(__e.__got);
    __d.__append(")");
  }
  return __d;
}

template <class _T>
consteval void __append_fill(std::vector<__u64>& __in, const _T& __fill) {
  if constexpr (__is_code_v<_T>) {
    __in.push_back(__access::__raw(__fill));
  } else if constexpr (__is_code_list_v<_T>) {
    const __sz __pos = __in.size();
    __in.push_back(0);
    __u64 __count = 0;
    for (const code& __elem : __fill) {
      __in.push_back(__access::__raw(__elem));
      ++__count;
    }
    __in[__pos] = __count;
  }
}

template <__frag_kind _Kind, fixed_text _Text, class... _Fills>
consteval code __make_fragment(const _Fills&... __fills) {
  constexpr __frag_err __chk = __validate_fragment<_Kind, _Fills...>(_Text.view());
  static_assert(__chk.__ok, __format_frag_diag<_Kind, _Text, _Fills...>());
  std::vector<__u64> __in;
  __in.push_back(static_cast<__u64>(_Kind));
  (__append_fill(__in, __fills), ...);
  return __access::__code(
      __v(__l0::__op_code_fragment, __in.data(), static_cast<unsigned>(__in.size()),
          _Text.view()));
}

}  // namespace __impl

consteval std::string error::message() const {
  __l0::__u64 __in[1] = {__n};
  return __impl::__string(__l0::__op_error_message, __in, 1);
}

consteval bool is_entity(info __i) { return (__impl::__kind(__i) & __l0::__kind_entity) != 0; }
consteval bool is_declaration(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_declaration) != 0;
}
consteval bool is_reference(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_reference) != 0;
}
consteval bool is_expression(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_expression) != 0;
}
consteval bool is_namespace(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_namespace) != 0;
}
consteval bool is_type(info __i) { return (__impl::__kind(__i) & __l0::__kind_type) != 0; }
consteval bool is_function(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_function) != 0;
}
consteval bool is_variable(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_variable) != 0;
}
consteval bool is_template(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_template) != 0;
}
consteval bool is_parameter(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_parameter) != 0;
}
consteval bool is_definition(info __i) {
  return (__impl::__kind(__i) & __l0::__kind_definition) != 0;
}
consteval bool is_call(info __i) { return (__impl::__kind(__i) & __l0::__kind_call) != 0; }

consteval std::vector<info> lookup(std::string_view __qualified_name) {
  return __impl::__infos(__l0::__op_lookup, nullptr, 0, __qualified_name);
}

consteval std::vector<info> lookup(info __scope, std::string_view __identifier) {
  __l0::__u64 __in[1] = {__access::__raw(__scope)};
  return __impl::__infos(__l0::__op_lookup_in, __in, 1, __identifier);
}

consteval std::string identifier_of(info __i) {
  __l0::__u64 __in[1] = {__access::__raw(__i)};
  return __impl::__string(__l0::__op_identifier_of, __in, 1);
}

consteval std::string display_string_of(info __i) {
  __l0::__u64 __in[1] = {__access::__raw(__i)};
  return __impl::__string(__l0::__op_display_string_of, __in, 1);
}

consteval info parent_of(info __entity) {
  return __impl::__info1(__l0::__op_parent_of, __entity);
}

consteval std::vector<info> parameters_of(info __function) {
  return __impl::__infos1(__l0::__op_parameters_of, __function);
}

consteval std::vector<info> declarations_of(info __entity) {
  return __impl::__infos1(__l0::__op_declarations_of, __entity);
}

consteval info entity_of(info __declaration) {
  return __impl::__info1(__l0::__op_entity_of, __declaration);
}

consteval std::vector<info> references_to(info __entity) {
  return __impl::__infos1(__l0::__op_references_to, __entity);
}

consteval info referent_of(info __reference) {
  return __impl::__info1(__l0::__op_referent_of, __reference);
}

consteval range name_range_of(info __i) {
  return __impl::__range1(__l0::__op_name_range_of, __i);
}

consteval range extent_of(info __i) { return __impl::__range1(__l0::__op_extent_of, __i); }

consteval std::string source_text_of(range __r) {
  __l0::__u64 __in[2] = {__access::__file(__r), __access::__span(__r)};
  return __impl::__string(__l0::__op_source_text_of, __in, 2);
}

consteval bool is_editable(range __r) {
  if (!__r) return false;
  __l0::__u64 __in[2] = {__access::__file(__r), __access::__span(__r)};
  return __impl::__v(__l0::__op_is_editable, __in, 2) != 0;
}

consteval std::vector<info> calls_to(info __function) {
  return __impl::__infos1(__l0::__op_calls_to, __function);
}

consteval info callee_of(info __call) { return __impl::__info1(__l0::__op_callee_of, __call); }

consteval info callee_reference_of(info __call) {
  return __impl::__info1(__l0::__op_callee_reference_of, __call);
}

consteval std::vector<info> arguments_as_written(info __call) {
  return __impl::__infos1(__l0::__op_arguments_as_written, __call);
}

consteval code text(std::string_view __s) {
  return __access::__code(__impl::__v(__l0::__op_code_text, nullptr, 0, __s));
}

consteval code spell(info __entity) {
  return __access::__code(__impl::__v1(__l0::__op_code_spell, __access::__raw(__entity)));
}

consteval code identifier(std::string_view __name) {
  return __access::__code(__impl::__v(__l0::__op_code_identifier, nullptr, 0, __name));
}

consteval code copy(range __r) {
  __l0::__u64 __in[2] = {__access::__file(__r), __access::__span(__r)};
  return __access::__code(__impl::__v(__l0::__op_code_copy, __in, 2));
}

consteval code copy(info __i) { return copy(extent_of(__i)); }

template <class... _Pieces>
consteval code cat(const _Pieces&... __pieces) {
  // One more element than pieces, so that the array is never empty.
  __l0::__u64 __in[sizeof...(_Pieces) + 1] = {__access::__raw(__impl::__piece(__pieces))...};
  return __access::__code(__impl::__v(__l0::__op_code_cat, __in, sizeof...(_Pieces)));
}

template <fixed_text _Text, class... _Fills>
consteval code expression(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_expression, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code statement(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_statement, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code declaration(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_declaration, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code type(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_type, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code declarator(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_declarator, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code specifier(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_specifier, _Text>(__fills...);
}

template <fixed_text _Text, class... _Fills>
consteval code attribute(const _Fills&... __fills) {
  return __impl::__make_fragment<__impl::__frag_kind::__k_attribute, _Text>(__fills...);
}

consteval group new_group() {
  return __access::__group(__impl::__v(__l0::__op_new_group, nullptr, 0));
}

consteval void replace(range __r, code __c, edit_options __o) {
  __l0::__u64 __in[4] = {__access::__file(__r), __access::__span(__r), __access::__raw(__c),
                         __access::__raw(__o.atomic)};
  __impl::__v(__l0::__op_replace, __in, 4, __o.note);
}

consteval void report(severity __s, std::string_view __message) {
  __l0::__u64 __in[4] = {0, 0, 0, static_cast<__l0::__u64>(__s)};
  __impl::__v(__l0::__op_report, __in, 4, __message);
}

consteval void report(info __where, severity __s, std::string_view __message) {
  __l0::__u64 __in[4] = {1, __access::__raw(__where), 0, static_cast<__l0::__u64>(__s)};
  __impl::__v(__l0::__op_report, __in, 4, __message);
}

consteval void report(range __where, severity __s, std::string_view __message) {
  __l0::__u64 __in[4] = {2, __access::__file(__where), __access::__span(__where),
                         static_cast<__l0::__u64>(__s)};
  __impl::__v(__l0::__op_report, __in, 4, __message);
}

consteval void expect_changed(info __reference_or_expression, std::string_view __why) {
  __impl::__v1(__l0::__op_expect_changed, __access::__raw(__reference_or_expression), __why);
}

consteval void expect_renamed(info __entity, std::string_view __new_identifier) {
  __impl::__v1(__l0::__op_expect_renamed, __access::__raw(__entity), __new_identifier);
}

}  // namespace v0
}  // namespace slip

#endif  // SLIP_META_H
