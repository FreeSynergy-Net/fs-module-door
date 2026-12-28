//! The rows of this crate. They are unit tests on purpose: the key text and the key file of another owner are crate-private, so no
//! caller outside can build trust from them.

mod hostile_rows;
#[cfg(unix)]
mod keyfile_rows;
mod plan_rows;
mod policy_rows;
mod support;
mod toml_rows;
mod verify_rows;
