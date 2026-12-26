use std::{pin::Pin, task::Poll};

use chrono::{DateTime, Utc};
use futures::{Future, future::FusedFuture};
#[cfg(target_os = "android")]
use mullvad_types::account::PlayPurchasePaymentToken;
use mullvad_types::{account::VoucherSubmission, device::Device, wireguard::WireguardData};

use super::{Error, PrivateAccountAndDevice, ResponseTx};

/// The one API call that the account manager has running.
///
/// A deletion sets the call that was running aside instead of ending it. That call goes on, but its
/// result is kept until it is known whether there still is an account that it can apply to.
pub(crate) struct CurrentApiCall {
    current_call: Option<Call>,
    call_aside: Option<Call>,
    /// What the call aside has resulted in, if it is done.
    result_aside: Option<ApiResult>,
}

impl CurrentApiCall {
    pub fn new() -> Self {
        Self {
            current_call: None,
            call_aside: None,
            result_aside: None,
        }
    }

    /// Ends all calls. Whoever waits for one is told.
    pub fn clear(&mut self) {
        if let Some(call) = self.current_call.take() {
            call.cancel();
        }
        self.clear_aside();
    }

    fn clear_aside(&mut self) {
        if let Some(call) = self.call_aside.take() {
            call.cancel();
        }
        if let Some(result) = self.result_aside.take() {
            result.cancel();
        }
    }

    fn set(&mut self, call: Call) {
        self.clear();
        self.current_call = Some(call);
    }

    /// Sets the current call aside until [`Self::resume`].
    pub fn set_deletion(&mut self, deletion: ApiCall<()>, tx: ResponseTx<()>) {
        self.call_aside = self.current_call.take();
        self.current_call = Some(Call::Deletion(deletion, Some(tx)));
    }

    /// Goes on with the call that was set aside as if nothing had happened. If it is done by now,
    /// [`Self::take_result`] has its result.
    pub fn resume(&mut self) {
        if self.current_call.is_none() {
            self.current_call = self.call_aside.take();
        }
    }

    /// The result of the current call, if that call was done before it was resumed. It has to be
    /// used before anything else can take the place of the call.
    pub fn take_result(&mut self) -> Option<ApiResult> {
        if self.call_aside.is_some() {
            return None;
        }
        let result = self.result_aside.take()?;
        self.current_call = None;
        Some(result)
    }

    /// Ends the timed key rotation, so that it can start again with another interval.
    pub fn clear_timed_rotation(&mut self) {
        // A key that was already replaced must not get lost.
        if self.result_aside.is_some() {
            return;
        }
        for call in [&mut self.current_call, &mut self.call_aside] {
            if matches!(call, Some(Call::TimerKeyRotation(_))) {
                *call = None;
            }
        }
    }

    pub fn set_login(&mut self, login: ApiCall<PrivateAccountAndDevice>, tx: ResponseTx<()>) {
        self.set(Call::Login(login, Some(tx)));
    }

    pub fn set_oneshot_rotation(&mut self, rotation: ApiCall<WireguardData>) {
        self.set(Call::OneshotKeyRotation(rotation));
    }

    pub fn set_timed_rotation(&mut self, rotation: ApiCall<WireguardData>) {
        self.set(Call::TimerKeyRotation(rotation));
    }

    pub fn set_validation(&mut self, validation: ApiCall<Device>) {
        self.set(Call::Validation(validation));
    }

    pub fn set_expiry_check(&mut self, expiry_call: ApiCall<DateTime<Utc>>) {
        self.set(Call::ExpiryCheck(expiry_call));
    }

    pub fn set_voucher_submission(
        &mut self,
        voucher_call: ApiCall<VoucherSubmission>,
        tx: ResponseTx<VoucherSubmission>,
    ) {
        self.set(Call::VoucherSubmission(voucher_call, Some(tx)));
    }

    #[cfg(target_os = "android")]
    pub fn set_init_play_purchase(
        &mut self,
        init_play_purchase_call: ApiCall<PlayPurchasePaymentToken>,
        tx: ResponseTx<PlayPurchasePaymentToken>,
    ) {
        self.set(Call::InitPlayPurchase(init_play_purchase_call, Some(tx)));
    }

    #[cfg(target_os = "android")]
    pub fn set_verify_play_purchase(
        &mut self,
        verify_play_purchase_call: ApiCall<()>,
        tx: ResponseTx<()>,
    ) {
        self.set(Call::VerifyPlayPurchase(
            verify_play_purchase_call,
            Some(tx),
        ));
    }

    pub fn is_validating(&self) -> bool {
        matches!(
            &self.current_call,
            Some(Call::Validation(_)) | Some(Call::OneshotKeyRotation(_))
        )
    }

    pub fn is_checking_expiry(&self) -> bool {
        matches!(&self.current_call, Some(Call::ExpiryCheck(_)))
    }

    pub fn is_idle(&self) -> bool {
        self.current_call.is_none()
    }

    pub fn is_logging_in(&self) -> bool {
        use Call::*;
        matches!(&self.current_call, Some(Login(..)))
    }

    /// Nothing else may use or change the account until this is over.
    pub fn is_changing_account(&self) -> bool {
        self.is_logging_in() || self.is_deleting()
    }

    pub fn is_deleting(&self) -> bool {
        matches!(&self.current_call, Some(Call::Deletion(..)))
    }
}

impl Future for CurrentApiCall {
    type Output = ApiResult;

    fn poll(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let this = &mut *self;
        // This call may hold the connection that the deletion needs, so it has to go on.
        if let Some(call) = this.call_aside.as_mut()
            && this.result_aside.is_none()
            && let Poll::Ready(result) = Pin::new(call).poll(cx)
        {
            this.result_aside = Some(result);
        }

        match this.current_call.as_mut() {
            Some(call) => {
                let result = Pin::new(call).poll(cx);
                if result.is_ready() {
                    this.current_call = None;
                }
                result
            }
            None => panic!("Polled an unfinished future"),
        }
    }
}

impl FusedFuture for CurrentApiCall {
    fn is_terminated(&self) -> bool {
        self.current_call.is_none()
    }
}

pub(crate) type ApiCall<T> = Pin<Box<dyn Future<Output = Result<T, Error>> + Send>>;

enum Call {
    Login(ApiCall<PrivateAccountAndDevice>, Option<ResponseTx<()>>),
    TimerKeyRotation(ApiCall<WireguardData>),
    OneshotKeyRotation(ApiCall<WireguardData>),
    Validation(ApiCall<Device>),
    VoucherSubmission(
        ApiCall<VoucherSubmission>,
        Option<ResponseTx<VoucherSubmission>>,
    ),
    #[cfg(target_os = "android")]
    InitPlayPurchase(
        ApiCall<PlayPurchasePaymentToken>,
        Option<ResponseTx<PlayPurchasePaymentToken>>,
    ),
    #[cfg(target_os = "android")]
    VerifyPlayPurchase(ApiCall<()>, Option<ResponseTx<()>>),
    ExpiryCheck(ApiCall<DateTime<Utc>>),
    Deletion(ApiCall<()>, Option<ResponseTx<()>>),
}

impl Call {
    /// Drops the call and tells who waits for it. Requests that wait in the account manager itself
    /// are up to the account manager.
    fn cancel(self) {
        match self {
            Call::Login(_, tx) => answer_cancelled(tx, Error::AccountChange),
            Call::VoucherSubmission(_, tx) => answer_cancelled(tx, Error::AccountChange),
            #[cfg(target_os = "android")]
            Call::InitPlayPurchase(_, tx) => answer_cancelled(tx, Error::AccountChange),
            #[cfg(target_os = "android")]
            Call::VerifyPlayPurchase(_, tx) => answer_cancelled(tx, Error::AccountChange),
            Call::Deletion(_, tx) => answer_cancelled(tx, Error::DeletionUnknown),
            Call::TimerKeyRotation(_)
            | Call::OneshotKeyRotation(_)
            | Call::Validation(_)
            | Call::ExpiryCheck(_) => (),
        }
    }
}

fn answer_cancelled<T>(tx: Option<ResponseTx<T>>, error: Error) {
    if let Some(tx) = tx {
        let _ = tx.send(Err(error));
    }
}

impl futures::Future for Call {
    type Output = ApiResult;

    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        use Call::*;
        match &mut *self {
            Login(call, tx) => match Pin::new(call).poll(cx) {
                std::task::Poll::Ready(response) => {
                    std::task::Poll::Ready(ApiResult::Login(response, tx.take().unwrap()))
                }
                _ => std::task::Poll::Pending,
            },
            TimerKeyRotation(call) | OneshotKeyRotation(call) => {
                Pin::new(call).poll(cx).map(ApiResult::Rotation)
            }
            Validation(call) => Pin::new(call).poll(cx).map(ApiResult::Validation),
            VoucherSubmission(call, tx) => match Pin::new(call).poll(cx) {
                std::task::Poll::Ready(response) => std::task::Poll::Ready(
                    ApiResult::VoucherSubmission(response, tx.take().unwrap()),
                ),
                _ => std::task::Poll::Pending,
            },
            #[cfg(target_os = "android")]
            InitPlayPurchase(call, tx) => {
                if let std::task::Poll::Ready(response) = Pin::new(call).poll(cx) {
                    std::task::Poll::Ready(ApiResult::InitPlayPurchase(
                        response,
                        tx.take().unwrap(),
                    ))
                } else {
                    std::task::Poll::Pending
                }
            }
            #[cfg(target_os = "android")]
            VerifyPlayPurchase(call, tx) => {
                if let std::task::Poll::Ready(response) = Pin::new(call).poll(cx) {
                    std::task::Poll::Ready(ApiResult::VerifyPlayPurchase(
                        response,
                        tx.take().unwrap(),
                    ))
                } else {
                    std::task::Poll::Pending
                }
            }
            ExpiryCheck(call) => Pin::new(call).poll(cx).map(ApiResult::ExpiryCheck),
            Deletion(call, tx) => Pin::new(call)
                .poll(cx)
                .map(|response| ApiResult::Deletion(response, tx.take().unwrap())),
        }
    }
}

pub(crate) enum ApiResult {
    Login(Result<PrivateAccountAndDevice, Error>, ResponseTx<()>),
    Rotation(Result<WireguardData, Error>),
    Validation(Result<Device, Error>),
    VoucherSubmission(
        Result<VoucherSubmission, Error>,
        ResponseTx<VoucherSubmission>,
    ),
    #[cfg(target_os = "android")]
    InitPlayPurchase(
        Result<PlayPurchasePaymentToken, Error>,
        ResponseTx<PlayPurchasePaymentToken>,
    ),
    #[cfg(target_os = "android")]
    VerifyPlayPurchase(Result<(), Error>, ResponseTx<()>),
    ExpiryCheck(Result<DateTime<Utc>, Error>),
    Deletion(Result<(), Error>, ResponseTx<()>),
}

impl ApiResult {
    /// Tells who waits for this result that it can't be used anymore.
    fn cancel(self) {
        match self {
            ApiResult::Login(_, tx) => answer_cancelled(Some(tx), Error::AccountChange),
            // This has happened, whatever became of the account.
            ApiResult::VoucherSubmission(result, tx) => {
                let _ = tx.send(result);
            }
            #[cfg(target_os = "android")]
            ApiResult::InitPlayPurchase(result, tx) => {
                let _ = tx.send(result);
            }
            #[cfg(target_os = "android")]
            ApiResult::VerifyPlayPurchase(result, tx) => {
                let _ = tx.send(result);
            }
            ApiResult::Deletion(result, tx) => {
                let _ = tx.send(result);
            }
            ApiResult::Rotation(_) | ApiResult::Validation(_) | ApiResult::ExpiryCheck(_) => (),
        }
    }
}

#[cfg(test)]
mod test {
    use super::{ApiCall, ApiResult, CurrentApiCall, Error};
    use chrono::Utc;
    use futures::{channel::oneshot, poll};
    use mullvad_types::account::VoucherSubmission;

    type Answer<T> = oneshot::Sender<Result<T, Error>>;

    /// A call that waits for an answer.
    fn api_call<T: Send + 'static>() -> (Answer<T>, ApiCall<T>) {
        let (tx, rx) = oneshot::channel();
        (tx, Box::pin(async { rx.await.unwrap() }))
    }

    fn voucher_submission() -> VoucherSubmission {
        VoucherSubmission {
            time_added: 30,
            new_expiry: Utc::now(),
        }
    }

    /// The call that was running does not notice a deletion that fails.
    #[tokio::test]
    async fn test_resume_after_failed_deletion() {
        for answer_during_deletion in [false, true] {
            let mut current = CurrentApiCall::new();
            let (voucher_answer, voucher) = api_call();
            let (voucher_tx, mut voucher_rx) = oneshot::channel();
            current.set_voucher_submission(voucher, voucher_tx);
            let (deletion_answer, deletion) = api_call();
            let (deletion_tx, _deletion_rx) = oneshot::channel();
            current.set_deletion(deletion, deletion_tx);
            assert!(current.is_deleting() && current.is_changing_account());

            let mut voucher_answer = Some(voucher_answer);
            let mut answer_voucher = || {
                let answer = voucher_answer.take().unwrap();
                assert!(answer.send(Ok(voucher_submission())).is_ok());
            };
            if answer_during_deletion {
                answer_voucher();
            }
            // Its result has to wait, because there may be no account to use it on.
            assert!(poll!(&mut current).is_pending());

            assert!(deletion_answer.send(Err(Error::DeletionUnknown)).is_ok());
            assert!(matches!(
                (&mut current).await,
                ApiResult::Deletion(Err(Error::DeletionUnknown), _)
            ));
            current.resume();
            assert!(!current.is_changing_account());
            assert!(!current.is_idle());
            assert!(voucher_rx.try_recv().unwrap().is_none());

            let result = if answer_during_deletion {
                current.take_result().unwrap()
            } else {
                assert!(current.take_result().is_none());
                answer_voucher();
                (&mut current).await
            };
            assert!(matches!(result, ApiResult::VoucherSubmission(Ok(_), _)));
            assert!(current.is_idle());
        }
    }

    /// A call that is done must not run again, and its result must not get lost.
    #[tokio::test]
    async fn test_delete_again_with_a_result_aside() {
        let mut current = CurrentApiCall::new();
        let (voucher_answer, voucher) = api_call();
        let (voucher_tx, _voucher_rx) = oneshot::channel();
        current.set_voucher_submission(voucher, voucher_tx);
        assert!(voucher_answer.send(Ok(voucher_submission())).is_ok());

        for _ in 0..2 {
            let (deletion_answer, deletion) = api_call();
            let (deletion_tx, _deletion_rx) = oneshot::channel();
            current.set_deletion(deletion, deletion_tx);
            assert!(poll!(&mut current).is_pending());
            assert!(current.take_result().is_none());
            assert!(deletion_answer.send(Err(Error::DeletionUnknown)).is_ok());
            assert!(matches!((&mut current).await, ApiResult::Deletion(..)));
            current.resume();
        }

        assert!(matches!(
            current.take_result(),
            Some(ApiResult::VoucherSubmission(Ok(_), _))
        ));
        assert!(current.is_idle());
    }

    /// Without an answer the caller would think that the account manager is down.
    #[tokio::test]
    async fn test_clear_answers_everyone() {
        let mut current = CurrentApiCall::new();
        let (_voucher_answer, voucher) = api_call();
        let (voucher_tx, voucher_rx) = oneshot::channel();
        current.set_voucher_submission(voucher, voucher_tx);
        let (_deletion_answer, deletion) = api_call();
        let (deletion_tx, deletion_rx) = oneshot::channel();
        current.set_deletion(deletion, deletion_tx);

        current.clear();

        assert!(current.is_idle());
        assert!(matches!(
            voucher_rx.await.unwrap(),
            Err(Error::AccountChange)
        ));
        assert!(matches!(
            deletion_rx.await.unwrap(),
            Err(Error::DeletionUnknown)
        ));
    }

    /// A new interval also applies to the rotation that a deletion has set aside.
    #[tokio::test]
    async fn test_clear_timed_rotation_aside() {
        let mut current = CurrentApiCall::new();
        let (_rotation_answer, rotation) = api_call();
        current.set_timed_rotation(rotation);
        let (deletion_answer, deletion) = api_call();
        let (deletion_tx, _deletion_rx) = oneshot::channel();
        current.set_deletion(deletion, deletion_tx);

        current.clear_timed_rotation();
        assert!(current.is_deleting());

        assert!(deletion_answer.send(Err(Error::DeletionUnknown)).is_ok());
        assert!(matches!((&mut current).await, ApiResult::Deletion(..)));
        current.resume();
        assert!(current.is_idle());
    }
}
