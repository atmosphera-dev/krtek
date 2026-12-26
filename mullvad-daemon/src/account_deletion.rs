use crate::{Daemon, DaemonCommand, Error, ResponseTx, device};
use mullvad_types::account::AccountNumber;
use talpid_core::mpsc::Sender;
use talpid_error::ErrorExt;

/// Waits for `deletion` and has the daemon forget the account once it is gone. That does not depend
/// on the caller, who may have stopped waiting for the answer in `tx`.
pub(crate) async fn delete_and_forget(
    deletion: impl Future<Output = Result<(), device::Error>>,
    account_number: AccountNumber,
    daemon_tx: impl Sender<DaemonCommand>,
    tx: ResponseTx<(), Error>,
) {
    let result = deletion.await;
    match &result {
        // The number is of no use anymore. It still is when the account was not deleted.
        Ok(()) => {
            if let Err(error) = daemon_tx.send(DaemonCommand::ForgetAccount(account_number)) {
                log::error!(
                    "{}",
                    error.display_chain_with_msg("Failed to forget the deleted account")
                );
            }
        }
        Err(error) => {
            log::error!("{}", error.display_chain_with_msg("Delete account failed"));
        }
    }
    Daemon::oneshot_send(
        tx,
        result.map_err(Error::DeleteAccountError),
        "delete_account response",
    );
}

#[cfg(test)]
mod test {
    use super::delete_and_forget;
    use crate::{DaemonCommand, device};
    use futures::{
        StreamExt,
        channel::{mpsc, oneshot},
    };

    const ACCOUNT_NUMBER: &str = "1234123412341234";

    /// The caller is gone when its connection is cut or its deadline has passed.
    #[tokio::test]
    async fn test_forget_when_the_caller_is_gone() {
        let (daemon_tx, mut daemon_rx) = mpsc::unbounded();
        let (tx, rx) = oneshot::channel();
        drop(rx);

        delete_and_forget(async { Ok(()) }, ACCOUNT_NUMBER.to_owned(), daemon_tx, tx).await;

        let command = daemon_rx.next().await;
        assert!(matches!(
            command,
            Some(DaemonCommand::ForgetAccount(number)) if number == ACCOUNT_NUMBER
        ));
    }

    #[tokio::test]
    async fn test_remember_when_not_deleted() {
        let (daemon_tx, mut daemon_rx) = mpsc::unbounded();
        let (tx, rx) = oneshot::channel();
        let deletion = async { Err(device::Error::OtherAccount) };

        delete_and_forget(deletion, ACCOUNT_NUMBER.to_owned(), daemon_tx, tx).await;

        assert!(daemon_rx.next().await.is_none());
        assert!(rx.await.unwrap().is_err());
    }
}
