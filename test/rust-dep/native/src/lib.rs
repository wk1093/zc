pub mod shapes {
    #[derive(Clone, Debug, PartialEq)]
    pub struct Rect {
        pub w: f64,
        pub h: f64,
    }

    impl Rect {
        pub fn new(w: f64, h: f64) -> Self {
            Rect { w, h }
        }
        pub fn area(&self) -> f64 {
            self.w * self.h
        }
        pub fn scale(&mut self, k: f64) {
            self.w *= k;
            self.h *= k;
        }
        pub fn unit(&self) -> Unit {
            if self.w < 10.0 { Unit::Small } else { Unit::Large }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Unit {
        Small,
        Large,
    }
}

pub fn greet(name: &str) -> String {
    format!("hello, {name}")
}

pub fn parse(n: &str) -> Result<i64, std::num::ParseIntError> {
    n.parse()
}

pub fn apply<F: Fn(i32) -> i32>(f: F, x: i32) -> i32 {
    f(x)
}

pub fn words(s: &str) -> Vec<String> {
    s.split(' ').map(String::from).collect()
}

pub fn size<S: AsRef<str>>(s: S) -> usize {
    s.as_ref().len()
}

pub struct Tri {
    pub color: [f32; 3],
    pub corners: Vec<[f32; 2]>,
}

impl Tri {
    pub fn new(color: [f32; 3]) -> Self {
        Tri { color, corners: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] }
    }
    pub fn center(&self) -> [f32; 2] {
        [1.0 / 3.0, 1.0 / 3.0]
    }
}
