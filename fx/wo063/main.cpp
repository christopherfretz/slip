)]),
        AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization)
    );

    // 7. Hidden-friend `operator+` on `OuterTpl<Arg1>` agrees with Kiln.
    assert!(check_walk_agrees_with_kiln(u).is_empty());
    let walked = walked_with_text(u, src, 