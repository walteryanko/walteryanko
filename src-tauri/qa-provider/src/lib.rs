//! Compile the production provider module and run its existing offline tests.
//! This harness does not instantiate a provider, obtain a key, or call a service.
#![allow(dead_code)]

#[path = "../../src/ai.rs"]
mod ai;
