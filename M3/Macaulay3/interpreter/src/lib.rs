//! The Macaulay2 interpreter, ported to Rust.
//!
//! So far this covers the foundations: character classes ([`ctype`]), byte-string
//! utilities ([`strings`]), and nets, M2's two-dimensional text blocks ([`nets`]).

#![warn(clippy::pedantic)]

pub mod arithmetic;
pub mod ctype;
pub mod nets;
pub mod strings;
