//! What only tests need: a disk in memory that fails, stops and loses its power on purpose.

mod disk;
mod random;
mod story;

pub use disk::{Fault, SimDisk};
pub use random::Random;
pub use story::{story, story_of_large_values, Told};
