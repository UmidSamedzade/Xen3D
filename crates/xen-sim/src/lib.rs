//! Simulation: rigid bodies, cloth, soft bodies, particles, smoke and liquid, with caches.
//! The solvers know nothing of documents: xen-eval's `sim` module feeds them. All give the same result whatever the number of threads.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity)]
pub mod rigid;
pub mod contact;
pub mod fabric;
pub mod tree;
pub mod cloth;
pub mod soft;
pub mod cache;
pub mod noise;
pub mod force;
