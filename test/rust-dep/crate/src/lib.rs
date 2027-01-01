#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[no_mangle]
pub extern "C" fn rust_sum(point: Point) -> i32 {
    std::thread::spawn(move || point.x + point.y).join().unwrap()
}
