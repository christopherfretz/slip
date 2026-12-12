use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget};
use slip_kiln::snippet::{Snippet, parse};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let src = std::fs::read_to_string(path).unwrap();
    std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn(move || {
        for define in ["", "#define QUALIFIED\n"] {
            let src = format!("{define}{src}");
            println!("image {define:?}");
            let snippet = Snippet { files: &[("probe.cpp", &src)], main: "probe.cpp", include: &[], std: "c++20" };
            parse(&snippet, |parsed| {
                assert_eq!(parsed.errors, 0);
                let ast = parsed.ast;
                for d in ast.decls.ids() {
                    let node = ast.decls.get(d);
                    if node.kind() == DeclKind::FunctionTemplate {
                        println!("template {d:?} first={:?} lex={:?} scope={:?} friend={:?} linked={}", ast.first(d), ast.decls.lexical_ctx(d), node.ctx(), node.misc().friend(), ast.is_pattern_friend_link(d));
                    }
                    if node.kind() == DeclKind::Friend {
                        let FriendTarget::Decl(t) = ast.decls.friend_target(d) else { continue };
                        println!("friend {d:?} target={t:?} first={:?} key={:?} binding={:?} entity={:?}", ast.first(t), ast.entity_key(t), ast.friend_binding(d), ast.friend_entity(d));
                    }
                }
            }).unwrap();
        }
    }).unwrap().join().unwrap();
}
