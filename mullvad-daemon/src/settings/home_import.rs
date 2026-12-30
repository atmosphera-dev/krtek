//! Hold one uncommitted, process-local draft of an imported tunnel.
//!
//! It is saved into the settings as they are then. Only a change of what it replaces is left to the
//! user: that is refused once, and what was seen with the refusal can be replaced.

use super::{
    SettingsPersister,
    home_tunnel::{Credentials, Vault},
};
pub use krtek_private_paths::import::{Draft, Fault, IgnoredDirective, Refusal};
pub(crate) use krtek_private_paths::import::{Manual, manual, text};
use krtek_private_paths::{
    import::{self, edited_routes},
    import_replaces_a_change,
};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, PolicyError as LocalPolicyError, home_tunnel::HomeTunnel,
    split_dns::SplitDnsPolicy,
};
use std::time::Duration;
use tokio::time::Instant;
use uuid::Uuid;

/// Its keys don't stay in memory for longer.
const LONGEST_REVIEW: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Input(#[from] import::ImportError),
    #[error("Home draft is no longer pending")]
    NoDraft,
}

pub struct Preview {
    pub(crate) id: Uuid,
    pub(crate) profile: HomeTunnel,
    pub(crate) dns_search: Vec<String>,
    pub(crate) ignored: Vec<IgnoredDirective>,
}

struct Pending {
    id: Uuid,
    /// The settings that the user has seen.
    reviewed: LocalNetworkAccess,
    profile: HomeTunnel,
    credentials: Credentials,
    ends: Instant,
}

#[derive(Default)]
pub(crate) struct Imports(Option<Pending>);

#[derive(Debug, thiserror::Error)]
pub enum ConfirmError {
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error(transparent)]
    Save(#[from] super::Error),
}

impl Imports {
    pub(crate) fn preview(
        &mut self,
        draft: Draft,
        current: &LocalNetworkAccess,
    ) -> Result<Preview, ImportError> {
        // Routes are editable in review. Validate the complete candidate at confirmation,
        // before staging credentials or persisting.
        let id = Uuid::new_v4();
        self.0 = Some(Pending {
            id,
            reviewed: current.clone(),
            profile: draft.profile.clone(),
            credentials: draft.credentials,
            ends: Instant::now() + LONGEST_REVIEW,
        });
        Ok(Preview {
            id,
            profile: draft.profile,
            dns_search: draft.dns_search,
            ignored: draft.ignored,
        })
    }

    pub(crate) fn cancel(&mut self, id: Uuid) {
        if self.0.as_ref().is_some_and(|draft| draft.id == id) {
            self.0 = None;
        }
    }

    /// Returns when the import has waited for too long, and never if there is none.
    pub(crate) async fn is_too_old(&self) {
        match &self.0 {
            Some(draft) => tokio::time::sleep_until(draft.ends).await,
            None => std::future::pending().await,
        }
    }

    /// Wipes the keys, too.
    pub(crate) fn forget(&mut self) {
        self.0 = None;
    }

    pub(crate) async fn confirm(
        &mut self,
        id: Uuid,
        routes: Option<Vec<String>>,
        split_dns: Option<SplitDnsPolicy>,
        settings: &mut SettingsPersister,
        vault: &dyn Vault,
    ) -> Result<(), ConfirmError> {
        // The daemon can get here before it has forgotten it.
        if self
            .0
            .as_ref()
            .is_some_and(|draft| draft.ends <= Instant::now())
        {
            self.forget();
        }
        let pending = self
            .0
            .as_mut()
            .filter(|draft| draft.id == id)
            .ok_or(ImportError::NoDraft)?;
        let current = settings.local_network_access.clone();
        if import_replaces_a_change(&pending.reviewed, &current, split_dns.is_some()) {
            pending.reviewed = current;
            return Err(super::Error::UpdateFailed(Box::new(LocalPolicyError::Conflict)).into());
        }

        let mut profile = pending.profile.clone();
        if let Some(routes) = routes {
            profile.routed_prefixes = edited_routes(&routes).map_err(ImportError::from)?;
        }
        // Keep the reviewed preview on failed writes or validation. The
        // persister checks the complete candidate and stages the secret once.
        settings
            .save_home_tunnel(vault, profile, &pending.credentials, &current, split_dns)
            .await?;
        self.0 = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
