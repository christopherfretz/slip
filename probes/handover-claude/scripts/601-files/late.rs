// B: helper in a blocking read; main ends after its last check. args: fifo
use std::io::{Read,Write};
fn main(){let p=std::env::args().nth(1).unwrap();
 let f=std::fs::OpenOptions::new().read(true).write(true).open(&p).unwrap();
 let g=f.try_clone().unwrap();
 std::thread::spawn(move||{let mut b=[0u8;1];(&g).read_exact(&mut b).unwrap();(&g).write_all(&b).unwrap();});
 std::thread::sleep(std::time::Duration::from_millis(2));
 // "last check" done: tell the parent, then end normally
 println!("x");}
