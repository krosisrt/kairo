//! greet in a doc comment
use std::fmt;

pub const MAX: usize = 3;
static NAME: &str = "greet";

pub struct Greeter {
    name: String,
}

pub enum Mood { Happy, Sad }

pub trait Greet {
    fn greet(&self) -> String;
    fn twice(&self) -> String { format!("{}{}", self.greet(), self.greet()) }
}

impl Greet for Greeter {
    fn greet(&self) -> String {
        format!("hello {}", self.name)
    }
}

impl fmt::Display for Greeter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.greet())
    }
}

pub type Alias = Greeter;

mod inner {
    pub fn helper() {}
}

macro_rules! greet_macro { () => {} }

fn main() {
    let g = Greeter { name: "x".into() };
    println!("{}", g.greet());
}
