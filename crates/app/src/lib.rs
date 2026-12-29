//! The program that calls one API: `shop items list --page 2`.
//!
//! It is a copy of abracadapi with the document at its end, so nothing is compiled.

mod command;
mod embedded;
mod login;
mod run;
mod value;

pub use embedded::{Embedded, is_ours, write};
pub use login::{Options as LoginOptions, login, logout};
pub use run::run;
