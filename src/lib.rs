//! Draw a pixel-art dragon from a GitHub account's public activity.
//!
//! The pipeline runs one way: [`collect`] -> [`history`] -> [`dragon`] -> [`behavior`] /
//! [`motion`] / [`markings`] / [`coat`] -> [`render`] -> [`output`]. Everything after
//! collection is deterministic: it reads no clock, performs no I/O, and mutates no input.
#![warn(missing_docs)]

pub mod behavior;
pub mod coat;
pub mod collect;
pub mod dragon;
pub mod history;
pub mod markings;
pub mod motion;
pub mod output;
pub mod render;
pub mod sky;
