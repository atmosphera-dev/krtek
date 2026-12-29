use super::*;
use crate::settings::{small_file::tests::TestDir, storage};
use mullvad_types::wireguard::AssociatedAddresses;
use std::fs;
use talpid_types::net::wireguard::PrivateKey;

const ACCOUNT: &str = "1234123412341234";

fn logged_in(account_number: &str) -> PrivateDeviceState {
    PrivateDeviceState::LoggedIn(PrivateAccountAndDevice {
        account_number: account_number.to_owned(),
        device: PrivateDevice {
            id: "id".to_owned(),
            name: "ideal bongo".to_owned(),
            wg_data: WireguardData {
                private_key: PrivateKey::new_from_random(),
                addresses: AssociatedAddresses {
                    ipv4_address: "10.64.0.2/32".parse().unwrap(),
                    ipv6_address: "fc00::2/128".parse().unwrap(),
                },
                created: Utc::now(),
            },
            hijack_dns: false,
            created: Utc::now(),
        },
    })
}

/// A directory with a login, as the last run left it.
async fn with_login() -> (TestDir, PrivateDeviceState) {
    let dir = TestDir::new();
    let state = logged_in(ACCOUNT);
    let (mut cacher, before) = DeviceCacher::open(&dir.0).await;
    assert!(before.logged_out());
    cacher.write(&state).await.unwrap();
    (dir, state)
}

/// Makes the file unreadable. Gives back its content.
fn make_unreadable(path: &Path) -> Vec<u8> {
    let content = fs::read(path).unwrap();
    fs::remove_file(path).unwrap();
    fs::create_dir_all(path.join("in the way")).unwrap();
    content
}

fn make_readable(path: &Path, content: Vec<u8>) {
    fs::remove_dir_all(path).unwrap();
    fs::write(path, content).unwrap();
}

#[tokio::test]
async fn the_login_is_there_after_a_restart_also_if_the_next_one_cannot_be_saved() {
    let (dir, state) = with_login().await;
    let path = dir.0.join(DEVICE_CACHE_FILENAME);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let (mut cacher, read) = DeviceCacher::open(&dir.0).await;
    assert!(read == state);
    storage::block_writes(&path);
    assert!(cacher.write(&logged_in("4321432143214321")).await.is_err());
    drop(cacher);
    storage::unblock_writes(&path);
    assert!(DeviceCacher::open(&dir.0).await.1 == state);
}

#[tokio::test]
async fn no_login_stays_without_one_also_if_there_is_no_room_to_say_so() {
    for state in [PrivateDeviceState::LoggedOut, PrivateDeviceState::Revoked] {
        for blocked in [false, true] {
            let (dir, _) = with_login().await;
            let path = dir.0.join(DEVICE_CACHE_FILENAME);
            // Of a login that was interrupted by a kill.
            let unfinished = mullvad_fs::full_disk::temporary_path(&path);
            fs::write(unfinished, ACCOUNT).unwrap();
            let (mut cacher, _) = DeviceCacher::open(&dir.0).await;
            if blocked {
                storage::block_writes(&path);
            }
            cacher.write(&state).await.unwrap();
            drop(cacher);
            assert!(!dir.has(ACCOUNT));
            assert!(!DeviceCacher::open(&dir.0).await.1.logged_in());
        }
    }
}

#[tokio::test]
async fn a_damaged_login_is_deleted_and_nobody_is_logged_in() {
    let (dir, _) = with_login().await;
    let path = dir.0.join(DEVICE_CACHE_FILENAME);
    let good = fs::read(&path).unwrap();
    let cut_off = good[..good.len() - 5].to_vec();
    let zeros = vec![0; good.len()];
    for damaged in [vec![], cut_off, zeros, vec![0xff, 0xfe], b"[]".to_vec()] {
        fs::write(&path, damaged).unwrap();
        let (cacher, state) = DeviceCacher::open(&dir.0).await;
        assert!(state.logged_out());
        drop(cacher);
        assert!(!dir.has(ACCOUNT));
    }
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_login_is_left_for_the_next_start() {
    let (dir, state) = with_login().await;
    let path = dir.0.join(DEVICE_CACHE_FILENAME);
    let content = make_unreadable(&path);
    let (cacher, read) = DeviceCacher::open(&dir.0).await;
    assert!(read.logged_out());
    assert!(cacher.may_have_old_login());
    // Removing the device of an uninstalled Krtek has to say that it could not.
    assert!(DeviceCacher::new(&dir.0).await.is_err());
    drop(cacher);
    make_readable(&path, content);
    assert!(DeviceCacher::open(&dir.0).await.1 == state);
}

#[tokio::test]
async fn a_log_out_also_deletes_a_login_that_could_not_be_read() {
    let (dir, _) = with_login().await;
    let path = dir.0.join(DEVICE_CACHE_FILENAME);
    let content = make_unreadable(&path);
    let endpoint = mullvad_api::ApiEndpoint::new(
        "localhost".to_owned(),
        std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 1)),
    );
    let api = <mullvad_api::Runtime>::new(
        tokio::runtime::Handle::current(),
        &endpoint,
        #[cfg(target_os = "android")]
        None,
    )
    .mullvad_rest_handle(mullvad_api::proxy::ApiConnectionMode::Direct);
    api.availability.suspend();
    let (events, _keep) = mpsc::unbounded();
    let (manager, state) =
        AccountManager::spawn(api, &dir.0, RotationInterval::default(), events).await;
    assert!(state.logged_out());
    make_readable(&path, content);
    assert!(dir.has(ACCOUNT));
    manager.logout().await.unwrap();
    manager.shutdown().await;
    assert!(!dir.has(ACCOUNT));
}
