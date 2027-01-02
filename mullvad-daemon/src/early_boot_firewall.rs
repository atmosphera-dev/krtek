use mullvad_daemon::settings::{self, SettingsPersister};
use mullvad_types::settings::{Settings, local_network_access::LocalNetworkAccess};
use talpid_core::firewall::{self, Firewall, FirewallPolicy};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Failed to initialize firewall")]
    Firewall(#[from] firewall::Error),

    #[error("Failed to block the private ranges")]
    PrivatePaths(#[from] krtek_native_paths::Error),

    #[error("Failed to get settings path")]
    Path(#[from] mullvad_paths::Error),

    #[error("Failed to get settings")]
    Settings(#[from] settings::Error),
}

pub async fn initialize_firewall() -> Result<(), Error> {
    let settings = read_settings()
        .await
        .inspect_err(|err| {
            log::info!(
                "Not allowing LAN traffic due to failing to read settings: {}",
                err
            );
        })
        .ok();
    let allow_lan = settings.as_ref().is_some_and(|settings| settings.allow_lan);
    // Neither one waits for the other to work.
    let mullvad = block_all(allow_lan);
    let private = settings.map_or(Ok(()), |settings| {
        block_private_ranges(&settings.local_network_access)
    });
    mullvad.and(private)
}

/// These stay blocked when Mullvad's own rules go, until the daemon takes over.
fn block_private_ranges(policy: &LocalNetworkAccess) -> Result<(), Error> {
    let ranges = krtek_private_paths::private_capture_routes(policy);
    log::info!("Blocking {} private ranges", ranges.len());
    Ok(krtek_native_paths::boot_block(&ranges)?)
}

fn block_all(allow_lan: bool) -> Result<(), Error> {
    let mut firewall = Firewall::new(mullvad_types::TUNNEL_FWMARK, None, None)?;
    let policy = FirewallPolicy::Blocked {
        allow_lan,
        allowed_endpoint: None,
    };
    log::info!("Applying firewall policy {policy}");
    // This process ends right after it.
    firewall.openings().let_go()?;
    firewall.apply_policy(policy)?;
    Ok(())
}

async fn read_settings() -> Result<Settings, Error> {
    let path = mullvad_paths::settings_dir()?;
    // NOTE: This may fail if the daemon has not been restarted after an upgrade.
    //       This will cause `allow_lan` to be disabled during early boot. This
    //       is probably acceptable.
    Ok(SettingsPersister::read_only(&path).await)
}
