use mullvad_fs::full_disk::Access;
use mullvad_types::account::AccountNumber;
use std::path::Path;
use talpid_error::ErrorExt;
use tokio::io;

use crate::settings::small_file::SmallFile;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Failed to serialize account history")]
    Serialize(#[source] serde_json::Error),

    #[error("Unable to write account history file")]
    Write(#[source] io::Error),

    #[error("Write task panicked or was cancelled")]
    WriteCancelled(#[source] tokio::task::JoinError),
}

static ACCOUNT_HISTORY_FILE: &str = "account-history.json";

pub struct AccountHistory {
    file: SmallFile,
    number: Option<AccountNumber>,
}

fn is_account_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

impl AccountHistory {
    /// Always gives a history to start with. A file that can't be read is left alone.
    pub async fn new(settings_dir: &Path, current_number: Option<AccountNumber>) -> AccountHistory {
        let path = settings_dir.join(ACCOUNT_HISTORY_FILE);
        log::info!("Opening account history file in {}", path.display());
        let mut file = SmallFile::new(path, settings_dir, Access::Private);
        let stored = match file.read().await {
            Ok(stored) => stored.unwrap_or_default(),
            Err(error) => {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Failed to read account history")
                );
                return AccountHistory {
                    file,
                    number: current_number,
                };
            }
        };
        match String::from_utf8(stored) {
            Ok(number) if is_account_number(&number) => {
                return AccountHistory {
                    file,
                    number: Some(number),
                };
            }
            Ok(nothing) if nothing.is_empty() => (),
            _ => log::warn!("Failed to parse account history"),
        }
        let mut history = AccountHistory {
            file,
            number: current_number,
        };
        if let Err(error) = history.save_to_disk().await {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to save account history after opening it")
            );
        }
        history
    }

    /// Gets the account number in the history
    pub fn get(&self) -> Option<AccountNumber> {
        self.number.clone()
    }

    /// Replace the account number in the history
    pub async fn set(&mut self, new_entry: AccountNumber) -> Result<()> {
        self.number = Some(new_entry);
        self.save_to_disk().await
    }

    /// Remove account history
    pub async fn clear(&mut self) -> Result<()> {
        self.number = None;
        self.save_to_disk().await
    }

    /// Without a number there is no file, so that forgetting it needs no room.
    async fn save_to_disk(&mut self) -> Result<()> {
        match &self.number {
            Some(number) => self.file.replace(number.as_bytes().to_vec()).await,
            None => self.file.erase().await,
        }
        .map_err(Error::Write)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::small_file::tests::TestDir;

    const NUMBER: &str = "1234123412341234";

    #[tokio::test]
    async fn the_number_is_there_after_a_restart_until_it_is_cleared() {
        let dir = TestDir::new();
        let mut history = AccountHistory::new(&dir.0, None).await;
        assert_eq!(history.get(), None);
        history.set(NUMBER.to_owned()).await.unwrap();
        drop(history);
        let mut history = AccountHistory::new(&dir.0, None).await;
        assert_eq!(history.get().as_deref(), Some(NUMBER));
        history.clear().await.unwrap();
        drop(history);
        assert!(!dir.has(NUMBER));
        assert_eq!(AccountHistory::new(&dir.0, None).await.get(), None);
    }

    #[tokio::test]
    async fn a_failed_change_leaves_the_last_number_in_the_file() {
        let dir = TestDir::new();
        let mut history = AccountHistory::new(&dir.0, Some(NUMBER.to_owned())).await;
        crate::settings::storage::block_writes(&dir.0.join(ACCOUNT_HISTORY_FILE));
        assert!(history.set("4321432143214321".to_owned()).await.is_err());
        drop(history);
        assert!(dir.has(NUMBER));
    }

    #[tokio::test(start_paused = true)]
    async fn there_is_always_a_history_to_start_with() {
        let current = || Some(NUMBER.to_owned());
        for damaged in [&b""[..], b"12x", &[0; 16], &[0xff, 0xfe]] {
            let dir = TestDir::new();
            let path = dir.0.join(ACCOUNT_HISTORY_FILE);
            std::fs::write(&path, damaged).unwrap();
            let history = AccountHistory::new(&dir.0, current()).await;
            assert_eq!(history.get(), current());
            drop(history);
            assert_eq!(std::fs::read(&path).unwrap(), NUMBER.as_bytes());
        }
        let dir = TestDir::new();
        let unreadable = dir.0.join(ACCOUNT_HISTORY_FILE).join("in the way");
        std::fs::create_dir_all(&unreadable).unwrap();
        let history = AccountHistory::new(&dir.0, current()).await;
        assert_eq!(history.get(), current());
        assert!(unreadable.exists());
    }
}
