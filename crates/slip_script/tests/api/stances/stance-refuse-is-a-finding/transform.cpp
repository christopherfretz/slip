// spec: §7.8 rule 4
// `refuse(node, why)` records a refuse stance and a review report at the
// node's place; an entity is rejected with `wrong_kind`.
#include <slip/meta.h>

#if !defined(__slip_lib_meta_stances)
#error "__slip_lib_meta_stances must be defined"
#endif

using namespace slip;

consteval std::string errc_name(errc c) {
  switch (c) {
    case errc::invalid_handle: return "invalid_handle";
    case errc::wrong_kind: return "wrong_kind";
    case errc::invalid_argument: return "invalid_argument";
    case errc::not_editable: return "not_editable";
    case errc::unsupported: return "unsupported";
    case errc::limit_exceeded: return "limit_exceeded";
    case errc::refused: return "refused";
  }
  return "unknown";
}

consteval void transform() {
  info f = lookup("f")[0];
  try {
    refuse(f, "entity not a node");
    report(severity::note, "refuse(entity): returned");
  } catch (const error& e) {
    report(severity::note, "refuse(entity): " + errc_name(e.code()));
  }

  info call = calls_to(f)[0];
  refuse(call, "cannot rewrite this call");
  info decl = declarations_of(f)[0];
  refuse(decl, "cannot rewrite this declaration");
}
