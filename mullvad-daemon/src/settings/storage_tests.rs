use super::*;
use mullvad_types::settings::{
    SettingsKeyList,
    local_network_access::{LocalBypassRule, LocalNetworkAccess, split_dns::SplitDnsPolicy},
};
use std::fs;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("storage-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// With settings that a user has made, as the last run left them.
    async fn with_settings() -> (Self, Settings) {
        let dir = Self::new();
        let mut settings = dir.load().await;
        settings
            .update(|settings| settings.local_network_access = policy())
            .await
            .unwrap();
        let saved = settings.to_settings();
        (dir, saved)
    }

    fn file(&self) -> PathBuf {
        self.0.join(super::super::SETTINGS_FILE)
    }

    async fn load(&self) -> SettingsPersister {
        SettingsPersister::load(&self.0).await
    }

    /// Whether any file still has `text`.
    fn has(&self, text: &str) -> bool {
        fs::read_dir(&self.0).unwrap().any(|entry| {
            let bytes = fs::read(entry.unwrap().path()).unwrap_or_default();
            String::from_utf8_lossy(&bytes).contains(text)
        })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        // A directory that was kept as the damaged file is closed for its owner, too.
        #[cfg(unix)]
        if damaged_path(&self.file()).is_dir() {
            use std::os::unix::fs::PermissionsExt;
            let open = fs::Permissions::from_mode(0o700);
            fs::set_permissions(damaged_path(&self.file()), open).unwrap();
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn policy() -> LocalNetworkAccess {
    let id = uuid::Uuid::from_u128(1);
    LocalNetworkAccess {
        enabled: true,
        split_dns: SplitDnsPolicy {
            enabled: true,
            suffixes: vec!["home.arpa.".into()],
            home_resolver: Some("192.168.1.1".parse().unwrap()),
            local_rule_id: Some(id),
            ..Default::default()
        },
        rules: vec![LocalBypassRule {
            id,
            enabled: true,
            name: "My home".into(),
            cidrs: vec!["192.168.1.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }],
        ..Default::default()
    }
}

/// What is left of a settings file after a crash of the system, and other content.
fn damages(good: &[u8]) -> Vec<Vec<u8>> {
    vec![
        vec![],
        good[..good.len() / 2].to_vec(),
        vec![0; good.len()],
        b"[]".to_vec(),
        b"{}".to_vec(),
        br#"{"settings_version": 18, "allow_lan": "maybe"}"#.to_vec(),
    ]
}

/// Puts something in the way that is neither read, replaced nor deleted like a file.
fn block(path: &Path) {
    let _ = fs::remove_file(path);
    fs::create_dir_all(path.join("in the way")).unwrap();
}

/// The oldest format, with the same policy.
fn in_old_format(settings: &Settings) -> Vec<u8> {
    let old = include_str!("../migrations/v1_settings.json");
    let mut old: serde_json::Value = serde_json::from_str(old).unwrap();
    old["local_network_access"] = serde_json::to_value(&settings.local_network_access).unwrap();
    serde_json::to_vec(&old).unwrap()
}

fn unblock(path: &Path) {
    fs::remove_dir_all(path).unwrap();
}

fn safe(settings: Settings) -> Settings {
    Settings {
        #[cfg(not(target_os = "android"))]
        lockdown_mode: true,
        ..settings
    }
}

#[tokio::test]
async fn every_saved_change_is_also_in_the_copy() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    assert_eq!(
        fs::read(copy_path(&file)).unwrap(),
        fs::read(&file).unwrap()
    );
    // The copy can be missing after an update of Krtek, or be older after a kill.
    for old in [None, Some("{}")] {
        match old {
            Some(old) => fs::write(copy_path(&file), old).unwrap(),
            None => fs::remove_file(copy_path(&file)).unwrap(),
        }
        dir.load().await;
        assert_eq!(
            fs::read(copy_path(&file)).unwrap(),
            fs::read(&file).unwrap()
        );
    }
    #[cfg(unix)]
    for file in [copy_path(&file)].into_iter().chain(reserve_parts(&file)) {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn a_new_installation_has_the_defaults() {
    let dir = TestDir::new();
    let settings = dir.load().await;
    assert_eq!(settings.source(), Source::File);
    assert_eq!(settings.local_network_access, LocalNetworkAccess::default());
    #[cfg(not(target_os = "android"))]
    assert!(!settings.lockdown_mode);
}

#[tokio::test]
async fn a_missing_file_comes_back_from_the_copy() {
    let (dir, saved) = TestDir::with_settings().await;
    fs::remove_file(dir.file()).unwrap();
    assert_eq!(SettingsPersister::read_only(&dir.0).await, saved);
    assert!(!dir.file().exists());
    let settings = dir.load().await;
    assert_eq!(settings.source(), Source::Copy);
    assert_eq!(settings.to_settings(), saved);
    assert_eq!(dir.load().await.source(), Source::File);
}

#[tokio::test]
async fn a_damaged_file_is_kept_and_replaced_by_the_copy() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    let good = fs::read(&file).unwrap();
    for damaged in damages(&good) {
        fs::write(&file, &damaged).unwrap();
        fs::write(copy_path(&file), &good).unwrap();
        // The firewall rules at boot need the ranges, too.
        let at_boot = SettingsPersister::read_only(&dir.0).await;
        assert_eq!(at_boot, safe(saved.clone()));
        assert_eq!(fs::read(&file).unwrap(), damaged);

        let settings = dir.load().await;
        assert_eq!(settings.source(), Source::Copy);
        assert_eq!(settings.to_settings(), safe(saved.clone()));
        assert_eq!(fs::read(damaged_path(&file)).unwrap(), damaged);
        let again = dir.load().await;
        assert_eq!(again.source(), Source::File);
        assert_eq!(again.to_settings(), safe(saved.clone()));
    }
}

#[tokio::test]
async fn an_older_copy_is_brought_to_the_current_format() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    fs::write(copy_path(&file), in_old_format(&saved)).unwrap();
    fs::write(&file, "damaged").unwrap();
    let settings = dir.load().await;
    assert_eq!(settings.source(), Source::Copy);
    assert_eq!(settings.settings_version, saved.settings_version);
    assert_eq!(settings.local_network_access, saved.local_network_access);
}

#[tokio::test]
async fn without_a_usable_copy_there_are_defaults_and_the_damaged_file() {
    for copy in [None, Some("damaged, too")] {
        let (dir, _) = TestDir::with_settings().await;
        let file = dir.file();
        fs::write(&file, "damaged").unwrap();
        match copy {
            Some(copy) => fs::write(copy_path(&file), copy).unwrap(),
            None => fs::remove_file(copy_path(&file)).unwrap(),
        }
        let settings = dir.load().await;
        assert_eq!(settings.source(), Source::Defaults);
        assert_eq!(settings.local_network_access, LocalNetworkAccess::default());
        #[cfg(not(target_os = "android"))]
        assert!(settings.lockdown_mode);
        assert_eq!(fs::read(damaged_path(&file)).unwrap(), b"damaged");
        assert_eq!(dir.load().await.source(), Source::File);
    }
}

#[tokio::test(start_paused = true)]
async fn an_unusable_copy_is_kept_if_there_is_nothing_else() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    fs::remove_file(&file).unwrap();
    fs::write(copy_path(&file), "damaged").unwrap();
    assert_eq!(dir.load().await.source(), Source::Defaults);
    assert_eq!(fs::read(damaged_path(&file)).unwrap(), b"damaged");

    // A damaged settings file is not given up for it.
    fs::remove_file(&file).unwrap();
    fs::write(copy_path(&file), "older").unwrap();
    dir.load().await;
    assert_eq!(fs::read(damaged_path(&file)).unwrap(), b"damaged");
    fs::remove_file(&file).unwrap();
    block(&copy_path(&file));
    dir.load().await;

    fs::remove_file(damaged_path(&file)).unwrap();
    let _ = fs::remove_file(&file);
    dir.load().await;
    assert!(damaged_path(&file).is_dir());
    assert!(file.is_file() && copy_path(&file).is_file());
}

/// Killed after an unreadable file got its second name, before the new one was in its place.
#[tokio::test]
async fn a_file_that_is_readable_again_after_an_interrupted_save_is_used() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    fs::hard_link(&file, damaged_path(&file)).unwrap();
    fs::remove_file(copy_path(&file)).unwrap();
    let mut settings = dir.load().await;
    assert_eq!(settings.source(), Source::File);
    assert_eq!(settings.to_settings(), saved);
    // Both names are the same file, so it must not be emptied.
    #[cfg(unix)]
    assert!(empty(&damaged_path(&file)).is_err());
    assert!(settings.forget_damaged().await);
    assert_eq!(SettingsPersister::read_only(&dir.0).await, saved);
}

/// Killed after the damaged file was moved away, before the new one was in its place.
#[cfg(not(target_os = "android"))]
#[tokio::test]
async fn an_interrupted_repair_still_blocks_the_internet() {
    let (dir, saved) = TestDir::with_settings().await;
    fs::rename(dir.file(), damaged_path(&dir.file())).unwrap();
    assert_eq!(dir.load().await.to_settings(), safe(saved));
    fs::remove_file(dir.file()).unwrap();
    fs::remove_file(copy_path(&dir.file())).unwrap();
    let settings = dir.load().await;
    assert_eq!(settings.source(), Source::Defaults);
    assert!(settings.lockdown_mode);
}

#[tokio::test(start_paused = true)]
async fn a_file_that_cannot_be_read_is_tried_again() {
    let good = serde_json::to_vec(&Settings::default()).unwrap();
    for (failures, kind, tries) in [
        (0, io::ErrorKind::Other, 1),
        (4, io::ErrorKind::PermissionDenied, 5),
        (5, io::ErrorKind::Other, 5),
        (1, io::ErrorKind::NotFound, 1),
    ] {
        let mut tried = 0;
        let read = async || {
            tried += 1;
            if tried > failures {
                Ok(good.clone())
            } else {
                Err(kind.into())
            }
        };
        let result = read_patiently(read, Path::new("settings")).await;
        assert_eq!(result.is_ok(), failures < tries, "{failures} {kind}");
        assert_eq!(tried, tries, "{failures} {kind}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_file_that_cannot_be_read_is_moved_away() {
    let (dir, saved) = TestDir::with_settings().await;
    block(&dir.file());
    let settings = dir.load().await;
    assert_eq!(settings.source(), Source::Copy);
    assert_eq!(settings.to_settings(), safe(saved));
    assert!(dir.file().is_file());
    assert!(damaged_path(&dir.file()).is_dir());
}

#[tokio::test(start_paused = true)]
async fn nothing_is_written_until_an_unreadable_file_can_be_read_or_moved() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    block(&file);
    block(&damaged_path(&file));
    let mut settings = dir.load().await;
    assert_eq!(settings.to_settings(), safe(saved.clone()));
    let change = |settings: &mut Settings| settings.allow_lan = true;
    assert!(settings.update(change).await.is_err());
    assert!(!settings.allow_lan);
    assert!(file.is_dir());

    // It is readable again, and has something that the copy didn't have. That is kept for the next
    // start, because this run uses the copy everywhere.
    let mut newer = saved.clone();
    newer.local_network_access.rules[0].name = "Newer".into();
    unblock(&file);
    fs::write(&file, serde_json::to_vec(&newer).unwrap()).unwrap();
    assert!(settings.update(change).await.is_err());
    assert_eq!(settings.to_settings(), safe(saved.clone()));
    assert_eq!(dir.load().await.to_settings(), newer);

    // Also if it is a setting that loading changes on other systems or versions.
    let mut other = saved.clone();
    other.auto_connect = !saved.auto_connect;
    fs::write(&file, serde_json::to_vec(&other).unwrap()).unwrap();
    let is_replaced = settings.update(change).await.is_ok();
    assert_eq!(is_replaced, cfg!(target_os = "android"));

    // With the same settings as in use nothing can be lost.
    fs::write(&file, serde_json::to_vec(&settings.settings).unwrap()).unwrap();
    let toggle = |settings: &mut Settings| settings.allow_lan = !settings.allow_lan;
    assert!(settings.update(toggle).await.unwrap());
    let read = SettingsPersister::read_only(&dir.0).await;
    assert_eq!(read, settings.to_settings());
}

#[tokio::test(start_paused = true)]
async fn a_reset_also_replaces_a_file_that_is_readable_again() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    block(&file);
    block(&damaged_path(&file));
    let mut settings = dir.load().await;
    unblock(&file);
    let mut newer = saved;
    newer.local_network_access.rules[0].name = "Newer".into();
    fs::write(&file, serde_json::to_vec(&newer).unwrap()).unwrap();
    settings.reset(SettingsKeyList::default()).await.unwrap();
    assert!(!dir.has("Newer") && !dir.has("My home"));
    assert_eq!(
        SettingsPersister::read_only(&dir.0).await,
        settings.to_settings()
    );
    assert!(file.is_file());
}

#[cfg(not(target_os = "android"))]
#[tokio::test]
async fn there_is_a_rollout_seed_also_if_it_cannot_be_saved() {
    let dir = TestDir::new();
    let mut settings = dir.load().await;
    block_writes(&dir.file());
    let seed = settings.rollout_seed().await;
    assert_eq!(settings.rollout_threshold_seed, None);
    unblock(&temporary_path(&dir.file()));
    assert_eq!(settings.rollout_seed().await, seed);
    assert_eq!(dir.load().await.rollout_seed().await, seed);
}

#[tokio::test]
async fn a_reset_deletes_the_settings_everywhere() {
    let (dir, _) = TestDir::with_settings().await;
    fs::write(damaged_path(&dir.file()), r#"{"name": "My home""#).unwrap();
    let mut settings = dir.load().await;
    assert!(dir.has("My home"));
    settings.reset(SettingsKeyList::default()).await.unwrap();
    assert!(!dir.has("My home"));
    assert_eq!(
        dir.load().await.local_network_access,
        LocalNetworkAccess::default()
    );
}

#[tokio::test]
async fn a_reset_that_cannot_be_saved_does_not_leave_the_copy() {
    let (dir, _) = TestDir::with_settings().await;
    let mut settings = dir.load().await;
    block_writes(&dir.file());
    settings.reset(SettingsKeyList::default()).await.unwrap();
    assert!(!dir.has("My home"));
    unblock(&temporary_path(&dir.file()));
    assert_eq!(
        dir.load().await.local_network_access,
        LocalNetworkAccess::default()
    );
}

#[tokio::test]
async fn a_damaged_file_that_cannot_be_deleted_now_is_deleted_at_the_next_start() {
    let (dir, _) = TestDir::with_settings().await;
    let mut settings = dir.load().await;
    let damaged = damaged_path(&dir.file());
    block(&damaged);
    settings.forget_damaged().await;
    unblock(&damaged);
    fs::write(&damaged, "secret").unwrap();
    dir.load().await;
    assert!(!damaged.exists());
    // Only this one.
    fs::write(&damaged, "newer").unwrap();
    dir.load().await;
    assert!(damaged.exists());

    // Neither one that has replaced it.
    block(&damaged);
    settings.forget_damaged().await;
    unblock(&damaged);
    fs::write(dir.file(), "damaged later").unwrap();
    settings.save().await.unwrap();
    dir.load().await;
    assert_eq!(fs::read(&damaged).unwrap(), b"damaged later");
}

#[tokio::test]
async fn a_reset_says_when_the_damaged_file_could_come_back() {
    let (dir, _) = TestDir::with_settings().await;
    let mut settings = dir.load().await;
    assert!(settings.forget_damaged().await);
    let file = dir.file();
    block(&damaged_path(&file));
    // Marked, so it is never used.
    assert!(settings.forget_damaged().await);
    fs::remove_file(forget_path(&file)).unwrap();
    block_writes(&forget_path(&file));
    assert!(!settings.forget_damaged().await);
    assert!(settings.storage.completing.is_some());
    assert!(settings.reset(SettingsKeyList::default()).await.is_err());
    assert_eq!(settings.local_network_access, LocalNetworkAccess::default());
    // The defaults can't be saved either, so everything has to be deleted.
    block_writes(&file);
    assert!(settings.reset(SettingsKeyList::default()).await.is_err());
}

#[tokio::test]
async fn an_old_copy_that_cannot_be_replaced_is_deleted() {
    let (dir, _) = TestDir::with_settings().await;
    let mut settings = dir.load().await;
    let copy = copy_path(&dir.file());
    block_writes(&copy);
    settings
        .update(|settings| settings.local_network_access = Default::default())
        .await
        .unwrap();
    assert!(!copy.exists());
    assert!(!dir.has("My home"));
}

#[test]
fn a_file_that_cannot_be_deleted_can_be_emptied() {
    let dir = TestDir::new();
    let path = dir.0.join("file");
    assert!(empty(&path).is_err());
    fs::write(&path, "My home").unwrap();
    empty(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"");
}

#[tokio::test]
async fn a_migration_to_unusable_settings_leaves_the_file_and_the_copy() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    let mut old: serde_json::Value = serde_json::from_slice(&in_old_format(&saved)).unwrap();
    old["allow_lan"] = "maybe".into();
    let old = serde_json::to_vec(&old).unwrap();
    fs::write(&file, &old).unwrap();
    let copy = fs::read(copy_path(&file)).unwrap();
    let migrated = crate::migrations::migrate_all(&dir.0, &dir.0, &dir.0).await;
    assert!(migrated.is_err());
    assert_eq!(fs::read(&file).unwrap(), old);
    assert_eq!(fs::read(copy_path(&file)).unwrap(), copy);
    assert_eq!(dir.load().await.to_settings(), safe(saved));
}

#[tokio::test]
async fn unfinished_files_are_deleted_at_the_start() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    let names = [
        file.clone(),
        copy_path(&file),
        forget_path(&file),
        damaged_path(&file),
    ];
    for path in &names {
        fs::write(temporary_path(path), "of a killed process").unwrap();
    }
    dir.load().await;
    assert!(!dir.has("of a killed process"));
}

#[tokio::test]
async fn the_copy_is_made_again_when_that_is_possible() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    let copy = copy_path(&file);
    let mut settings = dir.load().await;
    assert!(settings.storage.completing.is_none());
    block_writes(&copy);
    settings
        .update(|settings| settings.allow_lan = true)
        .await
        .unwrap();
    assert!(settings.storage.completing.is_some());

    let completing = Completing::start(file.clone(), Duration::from_millis(5));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!copy.exists());
    unblock(&temporary_path(&copy));
    while !completing.0.is_finished() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(fs::read(copy).unwrap(), fs::read(file).unwrap());
}

#[tokio::test]
async fn a_save_that_fails_makes_the_copy_again() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    let mut tries = 0;
    let (result, complete) = with_settings(&file, true, |_| {
        tries += 1;
        Err::<(), _>(io::ErrorKind::StorageFull.into())
    });
    assert!(result.is_err() && complete);
    // At first, and three times for each file that was given up.
    assert_eq!(tries, 1 + 3 * (reserve_parts(&file).len() + 1));
    assert!(reserve_parts(&file).iter().all(|part| part.exists()));
    assert_eq!(
        fs::read(copy_path(&file)).unwrap(),
        fs::read(&file).unwrap()
    );

    // Also after something else that found room, like the note about a deletion.
    let (result, complete) = with_settings(&file, true, |_| {
        if copy_path(&file).exists() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(())
    });
    assert!(result.is_ok() && complete);
    assert!(copy_path(&file).exists());
    assert!(reserve_parts(&file).iter().all(|part| part.exists()));

    let mut settings = dir.load().await;
    assert!(settings.storage.completing.is_none());
    block_writes(&file);
    let change = |settings: &mut Settings| settings.allow_lan = true;
    assert!(settings.update(change).await.is_err());
    assert!(settings.storage.completing.is_some());
}

#[tokio::test]
async fn the_reserve_of_a_test_version_is_replaced() {
    let (dir, _) = TestDir::with_settings().await;
    let reserve = reserve_path(&dir.file());
    fs::remove_dir_all(&reserve).unwrap();
    fs::write(&reserve, "room").unwrap();
    assert!(dir.load().await.storage.completing.is_none());
    assert!(reserve.is_dir());
}

/// Another program may take what is given up before the change can use it.
#[tokio::test]
async fn a_change_gives_up_only_as_much_of_the_reserve_as_it_needs() {
    let (dir, _) = TestDir::with_settings().await;
    let file = dir.file();
    let left = || {
        let parts = reserve_parts(&file);
        parts.iter().filter(|part| part.exists()).count()
    };
    let (result, complete) = with_settings(&file, true, |_| match left() {
        2 => Err(io::ErrorKind::StorageFull.into()),
        left => Ok(left),
    });
    assert_eq!(result.unwrap(), 1);
    assert!(complete);
    assert_eq!(left(), 2);
}

/// It may have what the user has deleted since.
#[tokio::test]
async fn a_file_that_was_moved_away_is_never_used_again() {
    for marked in [false, true] {
        let (dir, _) = TestDir::with_settings().await;
        let file = dir.file();
        if marked {
            fs::write(forget_path(&file), "").unwrap();
        }
        fs::rename(&file, damaged_path(&file)).unwrap();
        fs::remove_file(copy_path(&file)).unwrap();
        let settings = dir.load().await;
        // One that only still has to be deleted is no sign of damage.
        let expected = if marked {
            Source::File
        } else {
            Source::Defaults
        };
        assert_eq!(settings.source(), expected);
        assert_eq!(settings.local_network_access, LocalNetworkAccess::default());
        assert_eq!(dir.has("My home"), !marked);
    }
}

#[test]
fn the_copy_is_only_given_up_while_the_settings_file_is_good() {
    let file = Path::new("settings.json");
    let reserve = reserve_parts(file);
    assert_eq!(spare(file, false), reserve);
    assert_eq!(spare(file, true), [reserve, vec![copy_path(file)]].concat());
}

#[tokio::test]
async fn a_migration_replaces_the_file_and_its_copy() {
    let (dir, saved) = TestDir::with_settings().await;
    let file = dir.file();
    let old = in_old_format(&saved);
    fs::write(&file, &old).unwrap();
    // If the new settings can't be written, the old ones are still there.
    block_writes(&file);
    let migrate = || crate::migrations::migrate_all(&dir.0, &dir.0, &dir.0);
    assert!(migrate().await.is_err());
    assert_eq!(fs::read(&file).unwrap(), old);
    unblock(&temporary_path(&file));
    migrate().await.unwrap();
    let migrated = fs::read(&file).unwrap();
    assert_eq!(fs::read(copy_path(&file)).unwrap(), migrated);
    let (settings, _) = parse(&migrated).await.unwrap();
    assert_eq!(settings.local_network_access, saved.local_network_access);
}

/// Take every block that is left.
#[cfg(unix)]
pub(crate) fn fill_disk(root: &Path, round: usize) {
    use std::io::Write;

    let mut size = 1 << 20;
    let mut number = 0;
    while size >= 512 {
        number += 1;
        let path = root.join(format!("filler-{round}-{number}"));
        let written = fs::File::create(path).and_then(|mut file| {
            file.write_all(&vec![0xa5; size])?;
            file.sync_all()
        });
        match written {
            Ok(()) => (),
            Err(error) if mullvad_fs::full_disk::is_full(&error) => size /= 2,
            Err(error) => panic!("{error}"),
        }
    }
}

/// Needs a small file system of its own, which it fills: `KRTEK_FULL_DISK` is a directory there.
#[cfg(unix)]
#[tokio::test]
#[ignore = "needs a small file system"]
async fn changes_are_saved_on_a_full_disk() {
    let disk = PathBuf::from(std::env::var_os("KRTEK_FULL_DISK").unwrap());
    let everything = TestDir(disk.join(uuid::Uuid::new_v4().to_string()));
    fs::create_dir(&everything.0).unwrap();
    let root = &everything.0;
    let dir = TestDir(root.join("settings"));
    fs::create_dir(&dir.0).unwrap();
    let mut settings = dir.load().await;
    for round in 0..40 {
        fill_disk(root, round);
        // Longer and shorter by turns, and with the changes of other days between them.
        let rules = if round % 2 == 0 { 40 } else { 1 };
        let name = format!("Round {round}");
        settings
            .update(|settings| {
                settings.local_network_access.rules = (0..rules)
                    .map(|id| LocalBypassRule {
                        id: uuid::Uuid::from_u128(id),
                        name: name.clone(),
                        ..policy().rules[0].clone()
                    })
                    .collect();
            })
            .await
            .unwrap_or_else(|error| panic!("round {round}: {}", error.display_chain()));
        let read = SettingsPersister::read_only(&dir.0).await;
        assert_eq!(read, settings.to_settings());
        // What the last round had is in no file any more.
        let old = round.checked_sub(1).map(|last| format!("Round {last}\""));
        assert!(old.is_none_or(|old| !dir.has(&old)), "round {round}");
        if round % 10 == 9 {
            settings = dir.load().await;
            assert_eq!(settings.source(), Source::File);
        }
    }
}
