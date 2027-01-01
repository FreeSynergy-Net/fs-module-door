//! The ask for a stamp, on the wire, and the host-side call that sends it to the door socket.
//!
//! Pattern: Proxy (`request_stamp` looks like a plain call over the connector's client). Deviation: none.

use std::io::{Read, Write};

use fs_connection_local::{CallError, Client, Message, Signed};
use fs_connection_local_contract::names::HostName;
use fs_connection_local_contract::{ConnectionId, StampedWord};
use fs_core_value::CheckedName as _;
use fs_core_value::Reference;

use crate::{Parent, Reason, Refused};

/// The ask on the wire: version byte 1, the audience (two-byte length and text), the 16 bytes of the connection id, the command key `module/word`
/// (two-byte length and text; length 0 for none), a flag byte and, when it is 1, the person to act for (two-byte length and text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// The host the stamp is for.
    pub audience: HostName,
    /// The id that host gave the connection.
    pub connection: ConnectionId,
    /// The person to act for (a delegated stamp).
    pub delegated: Option<Reference>,
    /// The stamp of a RUN: the run and the verified call it starts from. A run ask never names a person to act for.
    pub run: Option<RunOf>,
    /// The command (module and word) the stamp is asked for (one capability). A session seat (an AI) gets a stamp only for a command its
    /// profile grants; the host judges the command again against its own handler table.
    pub word: Option<StampedWord>,
}

/// What a run stamp is asked for: the reference of the run (the caller of its stamp) and the PARENT stamp, the [`Signed`] of the
/// verified call the run starts from. The door checks its own signature on the parent and takes the principal from it, never from a
/// field the host sends.
#[derive(Clone, Debug)]
pub struct RunOf {
    /// The reference of the run.
    pub run: Reference,
    /// The stamp of the call the run starts from. Private: a host makes it only from the [`Parent`] of a verified call.
    parent: Signed,
}

impl RunOf {
    /// A run asked for by the host that serves the call whose `Verified::parent` is `parent`: nothing else can give it a parent.
    #[must_use]
    pub fn new(run: Reference, parent: Parent<'_>) -> Self {
        Self {
            run,
            parent: parent.signed(),
        }
    }

    /// The stamp of the parent, as the door reads it.
    #[must_use]
    pub const fn parent(&self) -> &Signed {
        &self.parent
    }
}

impl PartialEq for RunOf {
    fn eq(&self, other: &Self) -> bool {
        self.run == other.run
            && self.parent.bytes == other.parent.bytes
            && self.parent.signature == other.parent.signature
    }
}

impl Eq for RunOf {}

impl Ask {
    /// The bytes of the ask; `None` when a text or the parent stamp is longer than the two-byte length of the wire can say (such an ask
    /// is never written cut).
    #[must_use]
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let mut out = vec![1];
        text(&mut out, self.audience.as_str())?;
        out.extend_from_slice(self.connection.as_bytes());
        text(
            &mut out,
            &self
                .word
                .as_ref()
                .map_or_else(String::new, StampedWord::canonical),
        )?;
        match (&self.delegated, &self.run) {
            (None, None) => out.push(0),
            (Some(person), None) => {
                out.push(1);
                text(&mut out, &person.canonical())?;
            }
            // A run ask never names a person: the door takes the principal from the parent stamp.
            (_, Some(run)) => {
                out.push(2);
                text(&mut out, &run.run.canonical())?;
                out.extend_from_slice(&run.parent.signature);
                out.extend_from_slice(&u16::try_from(run.parent.bytes.len()).ok()?.to_be_bytes());
                out.extend_from_slice(&run.parent.bytes);
            }
        }
        Some(out)
    }

    /// Reads the ask strictly; `None` for anything else.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (version, rest) = bytes.split_first()?;
        let (audience, rest) = read_text(rest).filter(|_| *version == 1)?;
        let (id, rest) = rest.split_first_chunk::<16>()?;
        let (word, rest) = read_text(rest)?;
        let word = if word.is_empty() {
            None
        } else {
            Some(StampedWord::parse(&word).filter(|w| w.canonical() == word)?)
        };
        let (flag, rest) = rest.split_first()?;
        let (delegated, run) = match flag {
            0 if rest.is_empty() => (None, None),
            1 => {
                let (person, rest) = read_text(rest)?;
                rest.is_empty().then_some(())?;
                (Some(Reference::parse(&person).ok()?), None)
            }
            2 => {
                let (run, rest) = read_text(rest)?;
                let (signature, rest) = rest.split_first_chunk::<64>()?;
                let (bytes, rest) = read_bytes(rest)?;
                rest.is_empty().then_some(())?;
                let parent = Signed {
                    bytes,
                    signature: *signature,
                };
                (
                    None,
                    Some(RunOf {
                        run: Reference::parse(&run).ok()?,
                        parent,
                    }),
                )
            }
            _ => return None,
        };
        Some(Self {
            audience: HostName::parse(&audience).ok()?,
            connection: ConnectionId::from_bytes(*id),
            delegated,
            run,
            word,
        })
    }
}

pub(crate) fn text(out: &mut Vec<u8>, value: &str) -> Option<()> {
    out.extend_from_slice(&u16::try_from(value.len()).ok()?.to_be_bytes());
    out.extend_from_slice(value.as_bytes());
    Some(())
}

fn read_bytes(bytes: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    let length = usize::from(u16::from_be_bytes(*length));
    (rest.len() >= length).then_some(())?;
    let (value, rest) = rest.split_at(length);
    Some((value.to_vec(), rest))
}

pub(crate) fn read_text(bytes: &[u8]) -> Option<(String, &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    let length = usize::from(u16::from_be_bytes(*length));
    (rest.len() >= length).then_some(())?;
    let (value, rest) = rest.split_at(length);
    Some((String::from_utf8(value.to_vec()).ok()?, rest))
}

/// Asks the door socket for a stamp: sends the [`Ask`] over a connection to the door and reads the stamp back. The caller of the
/// door is whoever holds the other end of `door`; what the stamp says about the caller comes from the door's own measurement.
///
/// The returned [`Signed`] is NOT checked by this call: it is the door's answer as it came. The host that later receives a call with
/// this stamp checks it with its own `DoorClient`; nothing here is a proof.
///
/// There is no time bound inside this call: it waits for the door as long as the stream waits. The caller sets the read and write
/// timeout on the stream of `door` (the connector's stream is a plain `Read + Write`); a stream without one can wait forever.
///
/// # Errors
/// [`Refused`] (always the same text): the door declined, the connection broke, or the answer carries no readable stamp; the cause is
/// [`Reason::Asked`] in the audit.
pub fn request_stamp<S: Read + Write>(door: &mut Client<S>, ask: &Ask) -> Result<Signed, Refused> {
    let no = || Refused::because(Reason::Asked);
    let body = ask.to_bytes().ok_or_else(no)?;
    let answer = door.call(None, body).map_err(|error| {
        let _: CallError = error;
        no()
    })?;
    Message::from_bytes(&answer)
        .and_then(|message| message.stamp)
        .ok_or_else(no)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ask_with_a_value_over_the_two_byte_length_is_not_written() {
        let ask = Ask {
            audience: HostName::parse("host-x").unwrap(),
            connection: ConnectionId::from_bytes([5; 16]),
            delegated: None,
            run: Some(RunOf {
                run: Reference::parse("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1").unwrap(),
                parent: Signed {
                    bytes: vec![0; usize::from(u16::MAX) + 1],
                    signature: [7; 64],
                },
            }),
            word: None,
        };
        assert!(ask.to_bytes().is_none());
    }
}

#[cfg(test)]
mod word_tests {
    use super::*;

    fn ask(word: Option<&str>) -> Ask {
        Ask {
            audience: HostName::parse("host-x").unwrap(),
            connection: ConnectionId::from_bytes([5; 16]),
            delegated: None,
            run: None,
            word: word.map(|w| StampedWord::parse(w).unwrap()),
        }
    }

    #[test]
    fn a_word_goes_over_the_wire_and_back() {
        let sent = ask(Some("files/list"));
        assert_eq!(Ask::from_bytes(&sent.to_bytes().unwrap()), Some(sent));
        let none = ask(None);
        assert_eq!(Ask::from_bytes(&none.to_bytes().unwrap()), Some(none));
    }

    #[test]
    fn a_word_that_is_not_the_module_slash_word_key_is_not_read() {
        for bad in [
            "Files/list",
            "1files/list",
            "files list",
            "files.list",
            "files",
            "files/",
            "/list",
            "files/list/more",
            "files/list!",
        ] {
            let mut bytes = ask(None).to_bytes().unwrap();
            let at = 1 + 2 + "host-x".len() + 16;
            bytes.splice(
                at..at + 2,
                (u16::try_from(bad.len()).unwrap().to_be_bytes())
                    .into_iter()
                    .chain(bad.bytes()),
            );
            assert_eq!(Ask::from_bytes(&bytes), None, "{bad}");
        }
    }
}
