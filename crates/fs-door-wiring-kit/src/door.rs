//! A whole door in miniature for the rows of a host: the real minter signs a stamp for a person and the real client checks it.
//!
//! Pattern: Facade over [`Minter`] and [`DoorClient`] with a fixed clock. The signing and the checking are the REAL ones; only the
//! decision ("may this person act?") is a fixed yes, because a row of a host proves the stamp, not the rights. Test support only.

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use fs_connection_local::{ConnectionFacts, Signed};
use fs_connection_local_contract::names::HostName;
use fs_connection_local_contract::{Acting, ConnectionId};
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_core_value::{CheckedName, Reference};
use fs_door_client::DoorClient;
use fs_door_service::{Decider, Declined, DoorKey, MintError, MintRequest, Minter};

/// The clock of the miniature door: one boot, one moment.
struct FixedTicks;

impl TicksSource for FixedTicks {
    fn read(&self) -> Option<(BootId, Ticks)> {
        Some((
            BootId::parse("test-boot").ok()?,
            Ticks::since_boot(Duration::from_secs(100)),
        ))
    }
}

/// Every decision is yes: the row proves the stamp, not the rights.
struct AlwaysYes;

impl Decider for AlwaysYes {
    fn decide(&self, _ask: &MintRequest, _origin: Acting, _epoch: u64) -> Result<(), Declined> {
        Ok(())
    }
}

/// A door that signs and a client that checks, with the same key and the same clock.
pub struct TestDoor {
    minter: Minter,
    client: DoorClient,
    audience: HostName,
}

impl TestDoor {
    /// A door whose key lives in `private_dir` (an empty folder only its owner can read: the key file rule is the real one) and whose
    /// stamps are for the host `audience`.
    ///
    /// # Errors
    /// A text naming what failed: the key, the minter or the audience name.
    pub fn new(private_dir: &Path, audience: &str) -> Result<Self, String> {
        let key = DoorKey::create(private_dir).map_err(|why| format!("{why:?}"))?;
        let public = key.public();
        let ticks: Arc<dyn TicksSource> = Arc::new(FixedTicks);
        let minter = Minter::new(key, Arc::clone(&ticks), Duration::from_secs(300), 1)
            .map_err(|why| format!("{why:?}"))?;
        Ok(Self {
            minter,
            client: DoorClient::new(public, audience, ticks),
            audience: HostName::parse(audience).map_err(|why| format!("{why:?}"))?,
        })
    }

    /// The connection facts a stamp made by [`stamp_for`](Self::stamp_for) is bound to.
    #[must_use]
    pub fn facts() -> ConnectionFacts {
        ConnectionFacts {
            connection: ConnectionId::from_bytes([9; 16]),
            peer: Self::peer(),
        }
    }

    fn peer() -> PeerFacts {
        PeerFacts {
            user: UserId::from_unix_uid(1000),
            pid: 42,
            started: ProcessStart::from_raw(5),
        }
    }

    /// The real stamp of a person (`person:<id>` as a reference text) for the connection of [`facts`](Self::facts).
    ///
    /// # Errors
    /// [`MintError`], or a text when the person is no reference.
    pub fn stamp_for(&self, person: &str) -> Result<Signed, String> {
        let caller = Reference::parse(person).map_err(|why| format!("{why:?}"))?;
        let ask = MintRequest {
            caller,
            acting: Acting::Person,
            seat: None,
            delegated: None,
            audience: self.audience.clone(),
            audiences: Vec::new(),
            home: None,
            principal: None,
            peer: Self::peer(),
            connection: ConnectionId::from_bytes([9; 16]),
            word: None,
            program: None,
        };
        self.minter
            .mint(&ask, &AlwaysYes)
            .map_err(|why: MintError| format!("{why:?}"))
    }

    /// The door announces its epoch and the client of the host hears it, so a stamp verified afterwards may write. The event is the
    /// REAL signed one (the minter signs, the client checks signature, boot and freshness); without this call a verified stamp reads only.
    ///
    /// # Errors
    /// A text naming what failed: the signing or the hearing.
    pub fn open_writes(&self) -> Result<(), String> {
        let event = self
            .minter
            .announce_epoch()
            .map_err(|why| format!("{why:?}"))?;
        self.client
            .hear_epoch(&event)
            .map_err(|why| format!("{:?}", why.audit_reason()))
    }

    /// The door raises its rights epoch by one and the client hears the event: every stamp made before it is refused from now on.
    ///
    /// # Errors
    /// A text naming what failed.
    pub fn raise_epoch(&self) -> Result<(), String> {
        let event = self
            .minter
            .raise_epoch()
            .map_err(|why| format!("{why:?}"))?;
        self.client
            .hear_epoch(&event)
            .map_err(|why| format!("{:?}", why.audit_reason()))
    }

    /// The client of the host: the REAL check of a stamp.
    #[must_use]
    pub fn client(&self) -> &DoorClient {
        &self.client
    }
}
