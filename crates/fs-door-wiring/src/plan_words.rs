//! The entry of the plan words on the door's own host: a verified call carries the plan bytes or the order to make the plan key.
//!
//! Pattern: Adapter (a `Handler<Verified>` of the connector) over two Chains that exist already: [`SignAndPlace`] and [`PlanKeyCreate`].
//! The call reaches this file only as a [`Verified`] of the door's own client (a person's stamp), so the asker is what the stamp says; the
//! body is `[tag, payload]`: tag 1 = sign and place the plan in the payload, tag 2 = make the plan key (no payload). A plan is up to 64 KiB, so
//! it travels as a body and never as a parameter of a command. Every refusal is the same equal code outward; the reason is the chain's
//! own audit line. The answer of tag 1 is the plan id in hex; the answer of tag 2 is the fingerprint, a newline and the certificate in hex.

use fs_connection_local::{Answer, Handler};
use fs_core_time::Utc;
use fs_door_client::Verified;
use fs_door_service::SignAsk;
use std::time::Duration;

use crate::{PlanKeyCreate, SignAndPlace};

/// Tag of the body: sign and place the plan that follows.
pub const SIGN_PLAN: u8 = 1;
/// Tag of the body: make the plan key.
pub const CREATE_KEY: u8 = 2;

/// The one code of every refusal (the chains audit their own reason).
const REFUSED: &str = "plan-word-refused";

/// Whether a person's real input is behind a verified call: read by the door from the seat record of the program that asks, never from the
/// body of the call.
pub trait PersonInput: Send + Sync {
    /// True only when the program that made this call takes a person's real input.
    fn behind(&self, call: &Verified) -> bool;
}

/// The two clocks a signature needs: a monotonic reading for the rate bound and the wall clock for the window of a key.
pub trait Clocks: Send + Sync {
    /// The monotonic reading.
    fn monotonic(&self) -> Duration;
    /// The wall clock.
    fn wall(&self) -> Utc;
}

/// The plan words behind the door's host.
pub struct PlanWords<'a, 'n, I, C> {
    sign: &'a SignAndPlace<'a, 'n>,
    create: &'a PlanKeyCreate<'a>,
    input: I,
    clocks: C,
}

impl<'a, 'n, I, C> PlanWords<'a, 'n, I, C> {
    /// The words over the two chains, the seat record of person input and the clocks.
    #[must_use]
    pub const fn new(
        sign: &'a SignAndPlace<'a, 'n>,
        create: &'a PlanKeyCreate<'a>,
        input: I,
        clocks: C,
    ) -> Self {
        Self {
            sign,
            create,
            input,
            clocks,
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let digits = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(digits[usize::from(byte >> 4)]));
        text.push(char::from(digits[usize::from(byte & 0x0f)]));
    }
    text
}

impl<I: PersonInput, C: Clocks> Handler<Verified> for PlanWords<'_, '_, I, C> {
    fn handle(&self, call: &Verified, body: &[u8]) -> Answer {
        let Some((tag, payload)) = body.split_first() else {
            return Answer::Refused(REFUSED);
        };
        let ask = SignAsk::from_verified(call, self.input.behind(call));
        match *tag {
            SIGN_PLAN => self
                .sign
                .run(&ask, payload, self.clocks.monotonic(), self.clocks.wall())
                .map_or(Answer::Refused(REFUSED), |id| {
                    Answer::Body(id.to_hex().into_bytes())
                }),
            CREATE_KEY if payload.is_empty() => {
                self.create
                    .run(&ask)
                    .map_or(Answer::Refused(REFUSED), |public| {
                        Answer::Body(
                            format!("{}\n{}", public.fingerprint, hex(&public.certificate))
                                .into_bytes(),
                        )
                    })
            }
            _ => Answer::Refused(REFUSED),
        }
    }
}
