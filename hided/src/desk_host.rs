//! What hided gives each Hide Bot seat's process (PRD Desk 1차, ADR 0066):
//! a Workspace capability that acts as Hide's own `hide:desk` under the
//! process's grant (`hide:desk:<grant>`) and holds only while that process
//! runs, the places it runs from, and the rooms it runs in (ADR 0073). The
//! core's seat runner starts and owns the process
//! (`hide-core/src/runtime/desk/seat.rs`); this side only issues, binds and
//! ends its identity.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hide_core::desk::{DeskCredential, DeskPlaces, DeskPlatform};
use hide_desk::host::House;
use hide_kit::panes::rooms::Rooms;
use hide_node::terminal::holder::Holders;

use crate::pane_auth::Registry;

pub struct DeskHost {
    registry: Arc<Registry>,
    port: u16,
    node: String,
    places: DeskPlaces,
    house: Result<House, String>,
}

impl DeskHost {
    /// `hide_dir` is the folder of the `hide` program beside this hided, which
    /// the Desk agent runs first on its `PATH`.
    pub fn new(
        registry: Arc<Registry>,
        port: u16,
        node: String,
        home: &Path,
        state_dir: &Path,
        hide_dir: PathBuf,
    ) -> Self {
        let house = Rooms::open(home, state_dir, hide_core::diagnostics::emit).and_then(|rooms| {
            Ok(House {
                rooms: Arc::new(rooms),
                holder: Holders::local_source()?,
            })
        });
        Self {
            registry,
            port,
            node,
            house,
            places: DeskPlaces {
                adapters: hide_kit::layout::desk_adapters(home),
                desk: hide_kit::layout::desk_dir(state_dir),
                hide_dir,
            },
        }
    }
}

impl DeskHost {
    fn issue_under(&self, grant: u64, nonce: String) -> Result<DeskCredential, String> {
        let context = hide_core::desk::desk_context(&self.node);
        let reference = self
            .registry
            .issue_desk(grant, &nonce, self.port, context)
            .map_err(str::to_owned)?;
        Ok(DeskCredential { reference, nonce })
    }
}

impl DeskPlatform for DeskHost {
    fn issue(&self, grant: u64) -> Result<DeskCredential, String> {
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes).map_err(|error| error.to_string())?;
        self.issue_under(grant, hex::encode(bytes))
    }

    fn issue_again(
        &self,
        grant: u64,
        nonce: &str,
        pid: u32,
        started: u64,
    ) -> Result<DeskCredential, String> {
        let credential = self.issue_under(grant, nonce.to_owned())?;
        self.bind(&credential, pid, started)
            .inspect_err(|_| self.revoke(&credential))?;
        Ok(credential)
    }

    fn bind(&self, credential: &DeskCredential, pid: u32, started: u64) -> Result<(), String> {
        let pid = i32::try_from(pid).map_err(|_| "pid out of range".to_owned())?;
        self.registry
            .bind_desk(&credential.reference, pid, started)
            .map_err(str::to_owned)
    }

    fn revoke(&self, credential: &DeskCredential) {
        self.registry.revoke_desk(&credential.reference);
    }

    fn places(&self) -> DeskPlaces {
        self.places.clone()
    }

    fn house(&self) -> Result<House, String> {
        self.house.clone()
    }
}
