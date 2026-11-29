)]);
        assert_eq!(res_ptr, AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization));
        assert_eq!(res_ptr.cause_str(), Some(