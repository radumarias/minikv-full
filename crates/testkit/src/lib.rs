//! What only tests need: a disk in memory that fails, stops and loses its power on purpose.

mod disk;
mod first_version;
mod group;
mod order;
mod random;
mod repairs;
mod story;
mod two_histories;

pub use disk::{Fault, SimDisk};
pub use first_version::{first_version_reads, records, without_the_mark, Record, MARK};
pub use group::{group_story, GroupTold};
pub use order::{fits_one_order, look_for_an_order, Asked, What};
pub use random::Random;
pub use repairs::{repair_story, Lived, Repaired};
pub use story::{story, story_of_large_values, Told};
pub use two_histories::{two_histories, TwoTold};
