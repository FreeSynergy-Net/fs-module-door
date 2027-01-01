//! The door word that signs an install plan: human-only, one equal refusal, a rate bound and an audit line per signature.
//!
//! Pattern: Chain of fail-closed checks over ports (Facade). The ORDER is the rule: (1) who asks: a person acting alone, with person
//! input, no run, no seat, no delegation; (2) the rate bound; (3) the door reads the plan bytes ITSELF into a typed view
//! ([`PlanReader`]); nothing the package service says is shown; (4) the person approves that view ([`Approval`]); (5) the key of the role
//! `plan` signs EXACTLY the bytes ([`PlanKey`]), and the id is `PlanId::of_plan` of them. Every refusal is the same value outward
//! ([`SignRefused`]); the reason goes to the audit only. The package service can only write the bytes and ask: it holds no key and no
//! seat that passes step 1.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use fs_connection_local_contract::Acting;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PlanId;
use fs_core_value::Reference;
use fs_door_client::Verified;
use fs_door_signing::MAX_PLAN;

/// Who asks to sign. Its fields are private and there is ONE constructor, from the call the door itself verified, so no caller can decide
/// that somebody is "human": the facts are the ones of the stamp and of the seat record, never of the body of the ask. The row is the
/// `compile_fail` below (E0451, a private field):
///
/// ```compile_fail,E0451
/// fn forge(actor: fs_core_value::Reference) -> fs_door_service::SignAsk {
///     fs_door_service::SignAsk {
///         actor,
///         acting: fs_connection_local_contract::Acting::Person,
///         origin: fs_connection_local_contract::Acting::Person,
///         is_run: false,
///         seat: None,
///         delegated: None,
///         person_input: true,
///     }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct SignAsk {
    actor: Reference,
    acting: Acting,
    origin: Acting,
    is_run: bool,
    seat: Option<ParticipantName>,
    delegated: Option<Reference>,
    person_input: bool,
}

impl SignAsk {
    /// The ask of the verified call `call`; `person_input` is what the seat record of the program that asks says (whether it takes a
    /// person's real input), read by the door from its own records.
    #[must_use]
    pub fn from_verified(call: &Verified, person_input: bool) -> Self {
        let stamp = call.stamp();
        Self {
            actor: stamp.caller().clone(),
            acting: stamp.acting(),
            origin: call.origin_acting(),
            is_run: stamp.acting() == Acting::Run,
            seat: stamp.seat().cloned(),
            delegated: stamp.delegated().cloned(),
            person_input,
        }
    }

    /// The actor of the stamp.
    #[must_use]
    pub fn actor(&self) -> &Reference {
        &self.actor
    }

    /// Whether this is a person acting alone with a person's real input: no run, no seat, no delegation, the actor and the origin are
    /// both a person. The ONE definition of "human" for the words of the door that only a person may run.
    #[must_use]
    pub fn is_human_alone(&self) -> bool {
        self.acting == Acting::Person
            && self.origin == Acting::Person
            && !self.is_run
            && self.seat.is_none()
            && self.delegated.is_none()
            && self.person_input
    }
}

/// What the person sees, read by the door from the plan bytes: typed values, never the text of the service. A plan has one or more steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanView {
    /// The steps, in the order of the plan.
    pub steps: Vec<StepView>,
}

/// One step of a plan as the person sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepView {
    /// What the step does: `install` or `remove`.
    pub action: String,
    /// The package system (`rpm`, `deb`).
    pub system: String,
    /// The package.
    pub package: String,
    /// The version of an install (none for a remove).
    pub version: Option<String>,
    /// The digest of the staged file of an install (none for a remove).
    pub digest: Option<String>,
}

impl StepView {
    /// An install step.
    #[must_use]
    pub fn install(system: &str, package: &str, version: &str, digest: &str) -> Self {
        Self {
            action: "install".to_owned(),
            system: system.to_owned(),
            package: package.to_owned(),
            version: Some(version.to_owned()),
            digest: Some(digest.to_owned()),
        }
    }

    /// A remove step.
    #[must_use]
    pub fn remove(system: &str, package: &str) -> Self {
        Self {
            action: "remove".to_owned(),
            system: system.to_owned(),
            package: package.to_owned(),
            version: None,
            digest: None,
        }
    }
}

/// Why the door did not sign. For the audit only; the asker sees [`SignRefused`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignReason {
    /// The asker is not a person acting alone with person input.
    NotHuman,
    /// Too many signatures in the window.
    RateBound,
    /// The bytes are longer than a plan may be; neither the reader nor the key saw them.
    TooBig,
    /// The plan bytes do not read as a plan.
    Unreadable,
    /// The person did not approve what was shown.
    NotApproved,
    /// The key could not sign.
    KeyFailed,
}

/// The one refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignRefused;

/// The door reads the plan bytes into the typed view (the plan crate implements it over the verified format).
pub trait PlanReader: Send + Sync {
    /// The view, or `None` when the bytes are not a plan.
    fn view(&self, bytes: &[u8]) -> Option<PlanView>;
}

/// The person at the seat approves exactly what is shown (a prompt of the human seat; never answered by a program).
pub trait Approval: Send + Sync {
    /// Whether the person approves this view of this plan id.
    fn approves(&self, person: &Reference, id: &PlanId, view: &PlanView) -> bool;
}

/// The key cannot sign (the reason is the key adapter's own and goes to its log; the door only needs the fact).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyUnavailable;

/// The key of the role `plan`, separate from the stamp key.
pub trait PlanKey: Send + Sync {
    /// The detached signature over exactly these bytes.
    ///
    /// # Errors
    /// [`KeyUnavailable`] when the key cannot sign.
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, KeyUnavailable>;
}

/// The audit of the door: one line per signature and per refusal.
pub trait SignAudit: Send + Sync {
    /// A plan was signed.
    fn signed(&self, person: &Reference, id: &PlanId, view: &PlanView);
    /// A request was refused (reason for the audit only).
    fn refused(&self, actor: &Reference, reason: SignReason);
}

/// A signature the door made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedPlan {
    /// The id of the plan (`PlanId::of_plan` of the bytes).
    pub id: PlanId,
    /// The detached signature, to be written next to the plan.
    pub signature: Vec<u8>,
}

/// The signing word.
pub struct PlanSigner<'a> {
    reader: &'a dyn PlanReader,
    approval: &'a dyn Approval,
    key: &'a dyn PlanKey,
    audit: &'a dyn SignAudit,
    window: Duration,
    most: usize,
    recent: Mutex<HashMap<String, VecDeque<Duration>>>,
}

impl<'a> PlanSigner<'a> {
    /// A signer that signs at most `most` plans in any `window`.
    #[must_use]
    pub fn new(
        reader: &'a dyn PlanReader,
        approval: &'a dyn Approval,
        key: &'a dyn PlanKey,
        audit: &'a dyn SignAudit,
        window: Duration,
        most: usize,
    ) -> Self {
        Self {
            reader,
            approval,
            key,
            audit,
            window,
            most,
            recent: Mutex::new(HashMap::new()),
        }
    }

    /// Signs the plan `bytes` for `ask` at `now` (the host's monotonic reading).
    ///
    /// # Errors
    /// [`SignRefused`]: always the same value; nothing was signed.
    pub fn sign(
        &self,
        ask: &SignAsk,
        bytes: &[u8],
        now: Duration,
    ) -> Result<SignedPlan, SignRefused> {
        let no = |reason| {
            self.audit.refused(&ask.actor, reason);
            Err(SignRefused)
        };
        if !ask.is_human_alone() {
            return no(SignReason::NotHuman);
        }
        if u64::try_from(bytes.len()).map_or(true, |len| len > MAX_PLAN) {
            return no(SignReason::TooBig);
        }
        if !self.within_rate(&ask.actor, now) {
            return no(SignReason::RateBound);
        }
        let Some(view) = self.reader.view(bytes) else {
            return no(SignReason::Unreadable);
        };
        let id = PlanId::of_plan(bytes);
        if !self.approval.approves(&ask.actor, &id, &view) {
            return no(SignReason::NotApproved);
        }
        let Ok(signature) = self.key.sign(bytes) else {
            return no(SignReason::KeyFailed);
        };
        self.audit.signed(&ask.actor, &id, &view);
        Ok(SignedPlan { id, signature })
    }

    /// Counts this request against the window of THIS person (a refused request counts too, so a loop of refusals cannot be free); the
    /// bound is per person, so one person cannot use up the others' signatures.
    fn within_rate(&self, person: &Reference, now: Duration) -> bool {
        let mut all = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        let recent = all.entry(person.canonical().clone()).or_default();
        while recent
            .front()
            .is_some_and(|at| now.saturating_sub(*at) >= self.window)
        {
            recent.pop_front();
        }
        if recent.len() >= self.most {
            return false;
        }
        recent.push_back(now);
        true
    }
}
