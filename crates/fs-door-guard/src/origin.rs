//! The kind of the actor that STARTED a chain, and what the guard does with it.
//!
//! Pattern: Policy (a compiled rule): a run stamp says only "run"; the kind of the actor that started it (`origin_acting`) is copied by the
//! door from the verified parent. The guard and every storing host judge by the ORIGIN, never by `acting()`: a run that an AI started is held to
//! the AI ceiling, a run a person started is not made a person by it (a human-only word needs a person acting, not a person's run).

use fs_connection_local_contract::names::SeatKind;
use fs_connection_local_contract::{Acting, ActorId};
use fs_core_value::CheckedName as _;
use std::sync::LazyLock;

use crate::module_operator::ActingKind;

/// Whether an origin sits at the AI ceiling: every origin but a person. A machine (a bot, a scheduler, an unattended run) acts unattended with
/// a person's principal exactly like an AI, so its ceiling is the AI ceiling and never above it (a kind may declare a LOWER one, never a
/// higher). `Run` is never an origin; if one arrives it is read as the strictest, so a bad value fails closed.
#[must_use]
pub const fn at_ai_ceiling(origin: Acting) -> bool {
    !matches!(origin, Acting::Person)
}

/// The kind a seat has for an origin at the ceiling: a seat of any kind other than `ai` or `machine` is told the stricter kind the origin
/// names, so an operator that treats `ai` specially cannot be dodged by another seat kind.
static AI_SEAT: LazyLock<SeatKind> =
    LazyLock::new(|| SeatKind::parse("ai").expect("ai is a valid seat kind"));
static MACHINE_SEAT: LazyLock<SeatKind> =
    LazyLock::new(|| SeatKind::parse("machine").expect("machine is a valid seat kind"));

fn ceiling_kind(origin: Acting) -> &'static SeatKind {
    if origin == Acting::Machine {
        &MACHINE_SEAT
    } else {
        &AI_SEAT
    }
}

/// What a module operator is told about who acts. A person only when the stamp is a person acting: the origin is a person, it is not a run
/// and the actor is not a seat. A run that a person started is `Run`. At a ceiling origin the actor is a seat of kind `ai` or `machine`
/// (a seat of another kind is told the origin's kind). A seat of a person origin keeps its own kind. It never gets looser than any source says.
#[must_use]
pub(crate) fn acting_kind(actor: &ActorId, origin: Acting, is_run: bool) -> ActingKind {
    let ceiling = at_ai_ceiling(origin);
    match actor {
        ActorId::Seat { kind, .. } if ceiling && kind != &*AI_SEAT && kind != &*MACHINE_SEAT => {
            ActingKind::Seat(ceiling_kind(origin).clone())
        }
        ActorId::Seat { kind, .. } => ActingKind::Seat(kind.clone()),
        ActorId::Person(_) if ceiling => ActingKind::Seat(ceiling_kind(origin).clone()),
        ActorId::Person(_) if is_run => ActingKind::Run,
        ActorId::Person(_) => ActingKind::Person,
        // `ActorId` may grow: an actor this code does not know is told as the strictest kind.
        _ => ActingKind::Seat(AI_SEAT.clone()),
    }
}

#[cfg(test)]
#[path = "origin_tests.rs"]
mod tests;
