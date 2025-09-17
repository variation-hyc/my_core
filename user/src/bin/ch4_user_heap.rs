#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::{Vec};

#[unsafe(no_mangle)]
fn main() -> i32 {
    println!("Testing Vec on kernel heap...");
    let mut v = Vec::new();
    v.push(10);
    v.push(20);
    v.push(30);
    v.pop();
    v.pop();
    v.push(40);
    v.push(50);
    println!("Vec content: {:?}", v);
    println!("Vec length: {}, capacity: {}", v.len(), v.capacity());
    println!("User heap test OK!");
    0
}
