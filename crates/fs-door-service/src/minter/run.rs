//! The stamp of a RUN: `Minter::mint_run` and the record of the runs the door stamped.
//!
//! Pattern: Template Method (verify the parent, bind the asker, decide, sign, record) in one function. Deviation: none.

use ed25519_dalek::Signature;
use fs_connection_local::Signed;
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::canonical::{DOMAIN_TAG, decode};
use fs_core_value::{CheckedName as _, PartyKind, PersonRef};

use super::{Decider, Declined, MintError, MintRequest, Minter, RunRecord};
use std::sync::PoisonError;

impl Minter {
    /// Mints the stamp of a RUN: acting is `Run`, the caller is the reference of the run, the principal is the one of the PARENT stamp.
    /// The parent must carry the door's own signature, this boot, a life that has not ended and a rights epoch no older than now; the
    /// principal never comes from the request. The door keeps (run, principal) until the parent ends: another principal for the same
    /// run in that time is `principal-conflict`. The stamp of the run carries the command of the parent (`word`), never the one of the ask. The asker must be a host (acting `Machine`) and the seat of the parent's audience.
    ///
    /// The decider may see (and approve) a request whose stamp is then dropped, because the record of the run refuses it afterwards
    /// (`principal-conflict`, `runs-full`): a decider must not act on the fact that it said yes. A run parent may itself start a run;
    /// the principal of the chain stays the one of the first parent.
    ///
    /// # Errors
    /// [`MintError`]; nothing is signed and nothing is recorded on an error.
    pub fn mint_run(
        &self,
        ask: &MintRequest,
        parent: &Signed,
        decider: &dyn Decider,
    ) -> Result<Signed, MintError> {
        let no = |code| MintError::Declined(Declined(code));
        let mut message = Vec::with_capacity(DOMAIN_TAG.len() + parent.bytes.len());
        message.extend_from_slice(DOMAIN_TAG.as_bytes());
        message.extend_from_slice(&parent.bytes);
        self.key
            .public()
            .verify_strict(&message, &Signature::from_bytes(&parent.signature))
            .map_err(|_| no("parent-invalid"))?;
        let parent_stamp = decode(&parent.bytes).map_err(|_| no("parent-invalid"))?;
        let (boot, now) = self.counter()?;
        if *parent_stamp.boot() != boot || parent_stamp.issued() > now {
            return Err(no("parent-invalid"));
        }
        if parent_stamp.expiry() <= now {
            return Err(no("parent-expired"));
        }
        if parent_stamp.rights_epoch() < self.epoch() {
            return Err(no("parent-stale"));
        }
        // The asker must be the host the parent was made for: a seated peer that merely holds someone's stamp cannot start a run
        // as that person. The seat of the asker stays in the run stamp.
        if ask
            .seat
            .as_ref()
            .is_none_or(|seat| seat.as_str() != parent_stamp.audience().as_str())
        {
            return Err(no("parent-not-asker"));
        }
        // The asker is a host (a machine seat), never an AI seat that is merely named like a host.
        if ask.acting != Acting::Machine {
            return Err(no("asker-not-host"));
        }
        // The principal of a stamp is always a person (the client refuses any other shape), so the kind is `Person` by the rule of
        // the stamp itself, not by a choice here.
        let principal = parent_stamp.principal().clone();
        let mut run_ask = ask.clone();
        run_ask.acting = Acting::Run;
        run_ask.delegated = None;
        // The command a run stamp is bound to is the one of the VERIFIED parent, never the word of the run ask (a host cannot loosen or
        // change it): a run under a bound stamp stays bound, a run under an unbound stamp stays unbound.
        run_ask.word = parent_stamp.word().cloned();
        run_ask.principal = Some(PersonRef {
            id: principal.clone(),
            kind: PartyKind::Person,
            frozen_copy: None,
        });
        // The origin is copied from the VERIFIED parent (never from the ask): a parent that is not a run is its own origin, a parent
        // that is a run already carries the origin of its first actor.
        let origin = (
            parent_stamp.origin_acting(),
            parent_stamp.origin_seat().cloned(),
        );
        // The reference of a run is a `urn:uuid:` reference minted by the host's run log (never a person or any other shape). The shape
        // alone does not make it a run: that comes from the asker's seat (a host) and the acting `Run` of the stamp.
        if !ask.caller.canonical().starts_with("urn:uuid:") {
            return Err(no("run-shape"));
        }
        let seat = ask.seat.clone().ok_or_else(|| no("parent-not-asker"))?;
        let signed = self.mint_with_origin(&run_ask, origin.clone(), decider)?;
        // Check and insert in ONE hold of the lock, after minting: two asks for the same run cannot both pass.
        let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        runs.retain(|_, record| record.ends > now);
        match runs.get(&run_ask.caller) {
            Some(known) if Some(&known.seat) != ask.seat.as_ref() => return Err(no("run-taken")),
            Some(known) if known.principal != principal => return Err(no("principal-conflict")),
            Some(known) if known.origin != origin => return Err(no("origin-conflict")),
            None if runs.len() >= self.run_limit => return Err(no("runs-full")),
            _ => {}
        }
        // The end moves only to the end of a parent that has the same principal AND the same origin (the two checks above).
        runs.insert(
            run_ask.caller,
            RunRecord {
                seat,
                principal,
                origin,
                ends: parent_stamp.expiry(),
            },
        );
        Ok(signed)
    }
}
