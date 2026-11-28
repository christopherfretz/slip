// spec: §5.6 rule 5
// Error handling for constant_value_of and value accessors: wrong_kind and
// invalid_handle (including forged value handles).
#include <slip/meta.h>

#include <bit>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

#define THROWS(code_expected, expr)                                           \
  [&]() consteval {                                                           \
    try {                                                                     \
      (void)(expr);                                                           \
      return false;                                                           \
    } catch (const error& e) {                                                \
      return e.code() == (code_expected);                                     \
    }                                                                         \
  }()

consteval void transform() {
  info sink = lookup("sink")[0];
  info decl = declarations_of(sink)[0];
  info ref = references_to(sink)[0];

  say(THROWS(errc::invalid_handle, constant_value_of(info{})), "constant_value_of(null info)");
  say(THROWS(errc::wrong_kind, constant_value_of(sink)), "constant_value_of(entity)");
  say(THROWS(errc::wrong_kind, constant_value_of(decl)), "constant_value_of(declaration)");
  say(THROWS(errc::wrong_kind, constant_value_of(ref)), "constant_value_of(reference)");

  // Null value accessors throw wrong_kind; predicates return false.
  say(!is_boolean(value{}) && !is_integer(value{}) && !is_string(value{}), "null predicates false");
  say(THROWS(errc::wrong_kind, as_boolean(value{})), "as_boolean(null)");
  say(THROWS(errc::wrong_kind, as_integer(value{})), "as_integer(null)");
  say(THROWS(errc::wrong_kind, as_string(value{})), "as_string(null)");

  // Mismatched kind accessors throw wrong_kind.
  say(THROWS(errc::wrong_kind, as_boolean(constant(1LL))), "as_boolean(int)");
  say(THROWS(errc::wrong_kind, as_integer(constant(true))), "as_integer(bool)");
  say(THROWS(errc::wrong_kind, as_string(constant(1LL))), "as_string(int)");
  say(THROWS(errc::wrong_kind, as_integer(constant("1"))), "as_integer(string)");

  // Forged value handle (TAG_VALUE = 7, unissued index) throws invalid_handle.
  value forged = std::bit_cast<value>((7ull << 48) | 0xbeefull);
  say(THROWS(errc::invalid_handle, is_boolean(forged)), "is_boolean(forged)");
  say(THROWS(errc::invalid_handle, is_integer(forged)), "is_integer(forged)");
  say(THROWS(errc::invalid_handle, is_string(forged)), "is_string(forged)");
  say(THROWS(errc::invalid_handle, as_boolean(forged)), "as_boolean(forged)");
  say(THROWS(errc::invalid_handle, as_integer(forged)), "as_integer(forged)");
  say(THROWS(errc::invalid_handle, as_string(forged)), "as_string(forged)");
  say(THROWS(errc::invalid_handle, forged == value{}), "forged == null");
}
