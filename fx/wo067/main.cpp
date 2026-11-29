, enum_ty, outer_ty)] {
        let ab = associated_set(u, &[ty_of(a), ty_of(b)]).as_known().unwrap().clone();
        let ba = associated_set(u, &[ty_of(b), ty_of(a)]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&ab), sorted_assoc(&ba), 