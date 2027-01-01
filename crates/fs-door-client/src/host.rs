//! The one way a host serves its connections: the connector's serve loop with the door client as the ONLY checker.
//!
//! Pattern: Facade (the connector's generic loop, closed over the one checker a host may use). A host calls this, never `serve` of the
//! connector with a checker of its own, so a handler can only be written for [`Verified`].
//!
//! A handler for any other type does not fit this entry point (the row is the `compile_fail` below; the error is E0277, the
//! trait `Handler<Verified>` is not implemented for it):
//!
//! ```compile_fail,E0277
//! use fs_connection_local::{Accepted, Answer, Audit, Handler};
//! use fs_door_client::{DoorClient, serve_host};
//!
//! struct Bare;
//! impl Handler<String> for Bare {
//!     fn handle(&self, _call: &String, _body: &[u8]) -> Answer { Answer::Body(Vec::new()) }
//! }
//!
//! fn wire(mut stream: std::os::unix::net::UnixStream, accepted: &Accepted, door: &DoorClient, audit: &dyn Audit) {
//!     let _ = serve_host(&mut stream, accepted, door, &Bare, audit);
//! }
//! ```

use std::io::{Read, Write};

use fs_connection_local::frame::FrameError;
use fs_connection_local::{Accepted, Audit, Handler, serve};

use crate::{DoorClient, Verified};

/// Serves one accepted connection until the peer closes it: every call is checked by `door` and reaches `handler` only as [`Verified`].
///
/// # Errors
/// The [`FrameError`] that ended the connection (a clean close is `Ok`).
pub fn serve_host<S: Read + Write>(
    stream: &mut S,
    accepted: &Accepted,
    door: &DoorClient,
    handler: &dyn Handler<Verified>,
    audit: &dyn Audit,
) -> Result<(), FrameError> {
    serve(stream, accepted, door, handler, audit)
}
