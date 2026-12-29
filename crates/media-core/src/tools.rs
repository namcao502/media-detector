//! Finds, checks and installs the external programs the app runs.

pub mod installer;
pub mod probe;
pub mod resolver;
pub mod rows;

#[cfg(test)]
mod tests;
