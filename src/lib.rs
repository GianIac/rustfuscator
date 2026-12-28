//! Rustfuscator provides macros for string and integer literals and a derive
//! for storing the fields of a struct in encrypted form.
//! Obfuscation is not a substitute for keeping secrets outside the binary.
//!
//! # String literals
//!
//! [`obfuscate_string!`] returns a copyable [`ObfStr`] handle. The first
//! access initializes a string cached for the lifetime of the process, once
//! per call site. Use [`obfuscate_str!`] when an API expects `&str` directly.
//!
//! ```
//! use rust_code_obfuscator::{obfuscate_str, obfuscate_string};
//!
//! let label = obfuscate_string!("ready");
//! let borrowed: &'static str = obfuscate_str!("ready");
//! assert_eq!(label, borrowed);
//! assert_eq!(label.into_string(), String::from("ready"));
//! ```
//!
//! # Integer literals
//!
//! [`obfuscate_num!`] accepts signed and unsigned integer literals, not
//! variables or arithmetic expressions. Use a suffix to specify the type.
//!
//! ```
//! use rust_code_obfuscator::obfuscate_num;
//!
//! let delta = obfuscate_num!(-12i16);
//! assert_eq!(delta + 15, 3);
//! ```
//!
//! # Named structs
//!
//! Deriving [`Obfuscate`] on `Settings` generates `ObfuscatedSettings`.
//! Its constructor takes fields in declaration order, using `&str` for
//! `String` fields. `get_clear()` returns a new instance of the original type.
//! Only `String`, `bool` and primitive integers are supported.
//!
//! ```
//! use rust_code_obfuscator::Obfuscate;
//!
//! #[derive(Obfuscate)]
//! struct Settings {
//!     name: String,
//!     enabled: bool,
//!     retries: u8,
//! }
//!
//! let stored = ObfuscatedSettings::new_clear("demo", true, 3);
//! let settings = stored.get_clear();
//! assert_eq!(settings.name, "demo");
//! assert!(settings.enabled);
//! assert_eq!(settings.retries, 3);
//! ```
//!
//! # Optional features
//!
//! - `secure_zeroize` clears generated storage on drop. It does not erase
//!   cached string literals or values returned by `get_clear()`.
//! - `verify_literals` checks string round trips when debug assertions are enabled.

pub use obfuscator_derive::*;
pub use rust_code_obfuscator_core::*;

#[cfg(feature = "secure_zeroize")]
pub use rust_code_obfuscator_core::zeroize;
