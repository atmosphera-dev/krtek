//! Everything that changes what NetworkManager has saved.
//!
//! When this program ends, it deletes its entries. Whatever is written after that stays, and nobody
//! keeps it up to date. So nothing can be written without being known here, and waited for.

use std::future::Future;
use tokio::task::JoinSet;

/// Each change of what is saved needs this. Only `Writers` gives it out.
pub(super) struct Writing(());

/// All that write at the moment.
#[derive(Default)]
pub(super) struct Writers(JoinSet<()>);

impl Writers {
    pub(super) fn start<F>(&mut self, write: impl FnOnce(Writing) -> F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        // Those that are done.
        while self.0.try_join_next().is_some() {}
        self.0.spawn(write(Writing(())));
    }

    /// After this there is only one that can write: whoever has called it.
    pub(super) async fn finish(mut self) -> Writing {
        while self.0.join_next().await.is_some() {}
        Writing(())
    }
}
