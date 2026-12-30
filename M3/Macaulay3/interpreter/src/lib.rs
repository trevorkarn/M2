//! The Macaulay2 interpreter, ported to Rust.
//!
//! So far this covers the foundations: character classes ([`char_class`]), byte-string
//! utilities ([`strings`]), and nets, M2's two-dimensional text blocks ([`nets`]).

#![warn(clippy::pedantic)]

pub mod arithmetic;
pub mod char_class;
pub mod lex;
pub mod nets;
pub mod strings;
