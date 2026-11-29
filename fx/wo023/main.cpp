));
        // Mixing a known type with a dependent type still fails closed!
        let rec_s = find_decl(u, DeclKind::CXXRecord, 