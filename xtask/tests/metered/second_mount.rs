//! N-2 of re-check 2: a second mount of kernel A (`#[path]`, as `include!`
//! would be) is another module with other types. It gives no access to the
//! first mount's lists, whose fields are as private to it as to any file.
#![forbid(unsafe_code)]

#[path = "kernel_digest.rs"]
mod metered;

#[allow(dead_code)]
#[path = "kernel_digest.rs"]
mod copy;

fn main() {
    let steps = metered::Steps::new();
    let mut real: metered::WorkStack<u32> = metered::WorkStack::new(1);
    real.bind(&steps);
    // The copy's types are not the kernel's.
    let _: &copy::WorkStack<u32> = &real; //~ E0308
    real.bind(&copy::Steps::new()); //~ E0308
    // Nor does the copy's code reach the kernel's fields.
    let _ = copy::WorkStack::<u32>::len(&real); //~ E0308
    let _ = real.pop();
}
