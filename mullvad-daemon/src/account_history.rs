use mullvad_types::account::AccountNumber;
use std::path::Path;
use talpid_error::ErrorExt;
use tokio::{
    fs,
    io::{self, AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Unable to open or read account history file")]
    Read(#[source] io::Error),

    #[error("Failed to serialize account history")]
    Serialize(#[source] serde_json::Error),

    #[error("Unable to write account history file")]
    Write(#[source] io::Error),

    #[error("Write task panicked or was cancelled")]
    WriteCancelled(#[source] tokio::task::JoinError),
}

static ACCOUNT_HISTORY_FILE: &str = "account-history.json";

pub struct AccountHistory {
    file: io::BufWriter<fs::File>,
    number: Option<AccountNumber>,
}

fn is_account_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

impl AccountHistory {
    pub async fn new(
        settings_dir: &Path,
        current_number: Option<AccountNumber>,
    ) -> Result<AccountHistory> {
        let mut options = fs::OpenOptions::new();
        cfg_select! {
            unix    => { options.mode(0o600); }
            windows => {
                // a share mode of zero ensures exclusive access to the file to *this* process
                options.share_mode(0);
            }
            _ => {}
        }

        let path = settings_dir.join(ACCOUNT_HISTORY_FILE);
        log::info!("Opening account history file in {}", path.display());
        let mut reader = options
            .write(true)
            .create(true)
            .read(true)
            .open(path)
            .await
            .map(io::BufReader::new)
            .map_err(Error::Read)?;

        let mut buffer = String::new();
        let (number, should_save): (Option<AccountNumber>, bool) =
            match reader.read_to_string(&mut buffer).await {
                Ok(_) if is_account_number(&buffer) => (Some(buffer), false),
                Ok(0) => (current_number, true),
                Ok(_) | Err(_) => {
                    log::warn!("Failed to parse account history");
                    (current_number, true)
                }
            };

        let file = io::BufWriter::new(reader.into_inner());
        let mut history = AccountHistory { file, number };
        if should_save && let Err(error) = history.save_to_disk().await {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to save account history after opening it")
            );
        }
        Ok(history)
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

    /// Removes `number` from the history, and leaves any other number there
    pub async fn forget(&mut self, number: &str) -> Result<()> {
        if self.number.as_deref() == Some(number) {
            self.clear().await?;
        }
        Ok(())
    }

    async fn save_to_disk(&mut self) -> Result<()> {
        self.file.get_mut().set_len(0).await.map_err(Error::Write)?;
        self.file
            .seek(io::SeekFrom::Start(0))
            .await
            .map_err(Error::Write)?;
        if let Some(ref number) = self.number {
            self.file
                .write_all(number.as_bytes())
                .await
                .map_err(Error::Write)?;
        }
        self.file.flush().await.map_err(Error::Write)?;
        self.file.get_mut().sync_all().await.map_err(Error::Write)
    }
}

#[cfg(test)]
mod test {
    use super::{AccountHistory, Error};

    /// Another account may have been logged in to while the first one was being deleted.
    #[tokio::test]
    async fn test_forget_only_the_given_number() {
        let directory =
            std::env::temp_dir().join(format!("krtek-history-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&directory).unwrap();

        let mut history = AccountHistory::new(&directory, Some("1234123412341234".to_owned()))
            .await
            .unwrap();
        history.forget("4321432143214321").await.unwrap();
        assert_eq!(history.get().as_deref(), Some("1234123412341234"));
        history.forget("1234123412341234").await.unwrap();
        assert_eq!(history.get(), None);

        // Opening it again shows what was saved.
        drop(history);
        let history = AccountHistory::new(&directory, None).await.unwrap();
        assert_eq!(history.get(), None);

        drop(history);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The number must not be offered anymore, even if it could not be removed from the file.
    #[tokio::test]
    async fn test_forget_with_unwritable_file() {
        let path =
            std::env::temp_dir().join(format!("krtek-history-{:016x}", rand::random::<u64>()));
        std::fs::write(&path, "1234123412341234").unwrap();
        let read_only_file = tokio::fs::File::open(&path).await.unwrap();

        let mut history = AccountHistory {
            file: tokio::io::BufWriter::new(read_only_file),
            number: Some("1234123412341234".to_owned()),
        };
        assert!(matches!(
            history.forget("1234123412341234").await,
            Err(Error::Write(_))
        ));
        assert_eq!(history.get(), None);

        drop(history);
        std::fs::remove_file(&path).unwrap();
    }
}
