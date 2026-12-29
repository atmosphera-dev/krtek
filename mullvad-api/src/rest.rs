#[cfg(target_os = "android")]
pub use crate::https_client::SocketBypassRequest;
use crate::{
    ConnectionRoute, DnsResolver, SigsumPublicKey,
    access::AccessTokenStore,
    availability::ApiAvailability,
    https_client::{HttpsConnector, on_route},
    proxy::{ApiConnectionMode, ConnectionModeSource},
};
use duplicate::duplicate_item;
use futures::{
    TryFutureExt as _,
    channel::{mpsc, oneshot},
    stream::StreamExt,
};
use http_body_util::{BodyExt, Full};
use hyper::{
    Method, Uri,
    body::{Body, Buf, Bytes, Incoming},
    client::conn::http1,
    header::{self, HeaderValue},
};
use mullvad_types::account::AccountNumber;
use std::{
    convert::Infallible,
    error::Error as StdError,
    future::{Future, pending},
    io,
    net::SocketAddr,
    ops::{Deref, DerefMut},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::Notify,
    time::{sleep, timeout},
};
use tracing::{Level, instrument};

pub use hyper::StatusCode;

const USER_AGENT: &str = "mullvad-app";

pub type Result<T> = std::result::Result<T, Error>;

/// Default timeout for a [`Request`].
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Deadline to establish a TLS connection to the remote.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Describes all the ways a REST request can fail
#[derive(thiserror::Error, Debug, Clone)]
pub enum Error {
    #[error("REST client service is down")]
    RestServiceDown,

    #[error("Request cancelled")]
    Aborted,

    #[error("Hyper error")]
    HyperError(#[from] Arc<hyper::Error>),

    #[error("Invalid header value")]
    InvalidHeaderError,

    #[error("Connection failed")]
    Connect(#[source] Arc<io::Error>),

    #[error("DNS lookup failed")]
    Dns(#[source] Arc<io::Error>),

    #[error("HTTP error")]
    HttpError(#[from] Arc<http::Error>),

    #[error("Request timed out")]
    TimeoutError,

    /// The server may or may not have acted on the request. Only returned for requests that use
    /// [`Request::report_unanswered`].
    #[error("Request was sent but not answered")]
    Unanswered,

    #[error("Failed to deserialize data")]
    DeserializeError(#[from] Arc<serde_json::Error>),

    /// Unexpected response code
    #[error("Unexpected response status code {0} - {1}")]
    ApiError(StatusCode, String),

    /// The string given was not a valid URI.
    #[error("Not a valid URI {0}")]
    InvalidUri(#[from] Arc<http::uri::InvalidUri>),

    /// Failed to obtain versions
    #[error("Failed to obtain versions")]
    FetchVersions(#[from] Arc<anyhow::Error>),

    /// Body exceeded size limit
    #[error("Body exceeded size limit")]
    BodyTooLarge,

    #[error("Failed to deserialize sigsum data")]
    SigsumDeserializeError,

    /// Body contained invalid UTF-8
    #[error("Body contained invalid UTF-8")]
    InvalidUtf8Error,
}

impl From<Infallible> for Error {
    fn from(never: Infallible) -> Self {
        match never {}
    }
}

impl Error {
    pub fn is_network_error(&self) -> bool {
        matches!(
            self,
            Error::HyperError(_)
                | Error::TimeoutError
                | Error::Unanswered
                | Error::Connect(..)
                | Error::Dns(..)
        )
    }

    /// Return true if there was no route to the destination
    pub fn is_offline(&self) -> bool {
        let (Error::Connect(error) | Error::Dns(error)) = self else {
            return false;
        };

        // Get the raw os error.
        let raw_error = error.raw_os_error().or_else(|| {
            // Check the underlying error in case someone created a nested io::Error lasagna
            let cause = error.source()?;
            let error = cause.downcast_ref::<io::Error>()?;
            error.raw_os_error()
        });

        raw_error == Some(libc::ENETUNREACH)
    }

    pub fn is_aborted(&self) -> bool {
        matches!(self, Error::Aborted)
    }

    /// Returns a new instance for which `abortable_stream::Aborted` is mapped to `Self::Aborted`.
    fn map_aborted(self) -> Self {
        // Hyper returns `cancelled` if the request or underlying connection was dropped before it
        // was started. `is_user` is returned when the underlying connection is dropped while
        // the request is in-flight, but it may also be true for other errors triggered by us.
        if let Error::HyperError(error) = &self
            && (error.is_canceled() || error.is_user())
        {
            return Self::Aborted;
        }
        self
    }
}

/// An actor service for sending HTTP requests.
///
/// The service is tied to a specific host, specified in [RequestService::spawn].
/// It allows for on-demand termination of in-flight requests.
///
/// TLS connections are established by [`HttpsConnector`] and may be reused for multiple request.
pub struct RequestService {
    host: Arc<str>,
    requests_rx: mpsc::UnboundedReceiver<SendRequest>,
    access_tokens: AccessTokenStore,
    /// [`Notify`] that is used to signal whether [`Connection`] should be closed.
    reset: Arc<Notify>,
    /// The active HTTP connection to the server, if any.
    connection: Option<Connection>,
    dns_resolver: Arc<dyn DnsResolver>,
    connector: HttpsConnector,
    connection_mode_source: ConnectionModeSource,
    api_availability: ApiAvailability,
}

/// An active TCP stream where HTTP requests can be sent.
struct Connection {
    /// Handle for sending HTTP requests.
    send_request: http1::SendRequest<Full<Bytes>>,
    /// Time until an unused [`Connection`] should be discarded.
    idle_timeout: Duration,
    /// Abort handle for the tokio task driving the underlying I/O.
    connection_task: tokio::task::AbortHandle,
}

/// A handle to interact with a spawned `RequestService`.
#[derive(Debug, Clone)]
pub struct RequestServiceHandle {
    tx: Arc<mpsc::UnboundedSender<SendRequest>>,
    reset: Arc<Notify>,
    host: Arc<str>,
}

/// An actor message for `RequestService` to send `request`. Reply is sent on `response_tx`.
#[derive(Debug)]
pub struct SendRequest {
    request: Request<Full<Bytes>>,
    response_tx: oneshot::Sender<std::result::Result<Response<Incoming>, Error>>,
}

impl RequestService {
    /// Constructs a new [`RequestService`].
    pub fn spawn(
        host: impl Into<Arc<str>>,
        api_availability: ApiAvailability,
        connection_mode_source: impl Into<ConnectionModeSource>,
        dns_resolver: Arc<dyn DnsResolver>,
        #[cfg(target_os = "android")] socket_bypass_tx: Option<mpsc::Sender<SocketBypassRequest>>,
        #[cfg(any(feature = "api-override", test))] disable_tls: bool,
    ) -> RequestServiceHandle {
        let connection_mode_source = connection_mode_source.into();
        let connection_mode = connection_mode_source.initial();

        let connector = HttpsConnector::new(
            connection_mode,
            #[cfg(target_os = "android")]
            socket_bypass_tx.clone(),
            #[cfg(any(feature = "api-override", test))]
            disable_tls,
        );

        let (command_tx, command_rx) = mpsc::unbounded();
        let command_tx = Arc::new(command_tx);
        let reset = Arc::new(Notify::new());
        let host = host.into();
        let service = Self {
            host: Arc::clone(&host),
            dns_resolver,
            requests_rx: command_rx,
            reset: Arc::clone(&reset),
            connector,
            connection_mode_source,
            api_availability,
            connection: None,
            access_tokens: Default::default(),
        };
        let handle = RequestServiceHandle {
            host,
            tx: command_tx,
            reset,
        };
        tokio::spawn(service.run());
        handle
    }

    async fn run(mut self) -> Option<Infallible> {
        let reset = self.reset.clone();

        loop {
            let new_mode = async {
                match &mut self.connection_mode_source {
                    ConnectionModeSource::Static(_) => {
                        std::future::pending::<Option<ApiConnectionMode>>().await
                    }
                    ConnectionModeSource::Dynamic { change_rx, .. } => change_rx.next().await,
                }
            };

            let evict_connection = async {
                match &self.connection {
                    None => pending().await,
                    Some(c) => {
                        // To keep things simple, we does not take into account in-flight `Body`s
                        sleep(c.idle_timeout).await;
                        c.idle_timeout
                    }
                }
            };

            tokio::select! {
                biased;

                // Handle reset-commands
                _ = reset.notified() => self.close_connection(),

                // Handle change API access method
                mode = new_mode => self.on_new_connection_mode(mode?),

                // Handle request
                request = self.requests_rx.next() => self.on_send_request(request?).await,

                // Evict idle connections
                idle_for = evict_connection => {
                    tracing::trace!("Connection idle for {:.02}s. Evicting.", idle_for.as_secs_f32());
                    self.soft_close_connection();
                }
            }
        }
    }

    fn on_new_connection_mode(&mut self, mode: ApiConnectionMode) {
        self.soft_close_connection();
        self.connector.set_connection_mode(mode);
    }

    async fn on_send_request(
        &mut self,
        SendRequest {
            request,
            response_tx,
        }: SendRequest,
    ) {
        let reset = self.reset.clone();
        let result = tokio::select! {
            biased;

            r = self.send_request(request) => r,

            // Handle reset-commands during request processing.
            _ = reset.notified() => {
                self.close_connection();
                Err(Error::Aborted)
            }
        };
        let _ = response_tx.send(result);
    }

    /// Resolve `self.host` an IP and port. This uses the internal [`DnsResolver`].
    #[instrument(level = Level::TRACE, skip(self))]
    async fn resolve(&self) -> Result<(SocketAddr, Option<Box<dyn ConnectionRoute>>)> {
        const DEFAULT_PORT: u16 = 443;

        tracing::trace!("resolving {:?}", self.host);
        self.dns_resolver
            .resolve_for_connection(self.host.to_string())
            .await
            .and_then(|resolved| {
                let mut addr = *resolved
                    .addresses
                    .first()
                    .ok_or_else(|| io::Error::other("Empty DNS response"))?;
                if addr.port() == 0 {
                    addr.set_port(DEFAULT_PORT);
                }
                Ok((addr, resolved.route))
            })
            .map_err(Arc::new)
            .map_err(Error::Dns)
    }

    async fn connect(&mut self) -> Result<Connection> {
        let (addr, route) = self.resolve().await?;
        tracing::trace!("connecting to {addr} ({:?})", self.host);
        let idle_timeout = self.connector.idle_timeout();
        let connection = self
            .connector
            .connect(addr, &self.host, route.as_deref())
            .await
            .map_err(Arc::new)
            .map_err(Error::Connect)?;
        let (send_request, connection) = on_route(route.as_deref(), http1::handshake(connection))
            .await
            .map_err(Arc::new)
            .map_err(Error::Connect)??;

        Ok(Connection {
            send_request,
            idle_timeout,
            connection_task: tokio::spawn(async move {
                let _ = on_route(route.as_deref(), connection).await;
            })
            .abort_handle(),
        })
    }

    async fn send_request(&mut self, request: Request<Full<Bytes>>) -> Result<Response<Incoming>> {
        let method = request.request.method().clone();
        let uri = request.uri().clone();

        let mut result = self.send_request_timeout(request.clone()).await;

        // The access token may have expired since it was obtained.
        // Discard the token, fetch a new one, and give the request another chance.
        if let Some(account) = &request.account
            && let Err(Error::ApiError(_, code)) = &result
            && code == crate::INVALID_ACCESS_TOKEN
        {
            tracing::debug!("Access token was rejected. Retrying with a new one");
            self.access_tokens.invalidate_token(account);
            // Retry with new token
            result = self.send_request_timeout(request).await;
        }

        tracing::trace!("{method} {uri:?}");

        if let Err(err) = &result
            && err.is_network_error()
            && !self.api_availability.is_offline()
        {
            tracing::warn!(
                "request to {host:?} failed: {err:?}",
                host = uri.host().unwrap_or_default(),
            );
            self.close_connection();
            self.connection_mode_source.rotate().await;
        }

        result
    }

    async fn send_request_timeout(
        &mut self,
        request: Request<Full<Bytes>>,
    ) -> Result<Response<Incoming>> {
        let t = request.timeout;

        let future = self
            .send_request_inner(request)
            .map_err(|error| error.map_aborted());

        timeout(t, future)
            .await
            .map_err(|_timeout| Error::TimeoutError)
            .flatten()
    }

    async fn get_connection_inner(&mut self) -> Result<Connection> {
        // TODO: don't use `Option::take` once the new lifetime solver is stabilized
        let mut connection = match self.connection.take() {
            Some(connection) => connection,
            None => self.connect().await?,
        };

        connection.send_request.ready().await?;

        Ok(connection)
    }

    /// Get [`Self::connection`], or (if `None`), establish a new connection.
    ///
    /// Will retry up to `3` times on connection error.
    /// Returns [`Error::TimeoutError`] after [`CONNECT_TIMEOUT`].
    async fn get_connection(&mut self) -> Result<Connection> {
        timeout(CONNECT_TIMEOUT, async {
            let max_attempts = 3;
            let mut attempt = 0;
            loop {
                attempt += 1;

                match self.get_connection_inner().await {
                    Ok(connection) => return Ok(connection),
                    Err(e) if attempt >= max_attempts => return Err(e),
                    Err(e) => {
                        tracing::trace!("Connection error (attempt {attempt}/{max_attempts}): {e}");
                        continue;
                    }
                }
            }
        })
        .await
        .map_err(|_timeout| Error::TimeoutError)?
    }

    async fn send_request_inner(
        &mut self,
        mut request: Request<Full<Bytes>>,
    ) -> Result<Response<Incoming>> {
        let _ = self.api_availability.wait_for_unsuspend().await;

        if let Some(account) = &request.account {
            let connection = self.get_connection().await?;
            let connection = self.connection.insert(connection);
            let access_token = self
                .access_tokens
                .get_token(account, &self.host, &mut connection.send_request)
                .await?;
            let auth = HeaderValue::from_str(&format!("Bearer {access_token}"))
                .map_err(|_| Error::InvalidHeaderError)?;
            request
                .request
                .headers_mut()
                .insert(header::AUTHORIZATION, auth);
        }

        let connection = self.get_connection().await?;
        let connection = self.connection.insert(connection);
        let unanswered = request.unanswered.take().unwrap_or_default();
        unanswered.store(true, Ordering::SeqCst);
        let response = connection.send_request.send_request(request.request).await;
        // Hyper only cancels requests that it has not sent.
        if response
            .as_ref()
            .err()
            .is_none_or(hyper::Error::is_canceled)
        {
            unanswered.store(false, Ordering::SeqCst);
        }
        let response = response.map_err(Error::from)?;

        if !request.expected_status.contains(&response.status()) {
            if !request.expected_status.is_empty() {
                tracing::error!(
                    "Unexpected HTTP status code {}, expected codes [{}]",
                    response.status(),
                    request
                        .expected_status
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
            if !response.status().is_success() {
                let Err(e) = handle_error_response(response).await;
                return Err(e);
            }
        }

        Ok(Response::new(response))
    }
}

impl RequestService {
    /// Drop [`RequestService::connection`] and abort [`Connection::connection_task`].
    ///
    /// Any in-flight [`Body`] returned [`Self::send_request`] will be aborted.
    fn close_connection(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.connection_task.abort();
        }
    }

    /// Drop [`RequestService::connection`], preventing it to be used for new requests.
    ///
    /// This does not directly abort [`Connection::connection_task`], which keeps in-flight
    /// [`Body`]s active.
    fn soft_close_connection(&mut self) {
        self.connection = None;
    }
}

impl Drop for RequestService {
    fn drop(&mut self) {
        self.close_connection();
    }
}

impl RequestServiceHandle {
    /// Resets the corresponding RequestService, dropping all in-flight requests.
    pub fn reset(&self) {
        self.reset.notify_one();
    }

    /// Submits a [`Request`] for execution to the request service.
    async fn dispatch(&self, request: Request<Full<Bytes>>) -> Result<Response<Incoming>> {
        let unanswered = request.unanswered.clone();
        let (response_tx, response_rx) = oneshot::channel();
        self.tx
            .unbounded_send(SendRequest {
                request,
                response_tx,
            })
            .map_err(|_| Error::RestServiceDown)?;
        let result = response_rx
            .await
            .map_err(|_| Error::RestServiceDown)
            .flatten();
        match (result, unanswered) {
            (Err(_), Some(unanswered)) if unanswered.load(Ordering::SeqCst) => {
                Err(Error::Unanswered)
            }
            (result, _) => result,
        }
    }

    /// Get a [`RequestFactory`] that can be used to construct HTTP requests for dispatch on this [`RequestService`].
    pub fn request(&self) -> RequestFactory {
        RequestFactory {
            service: self.clone(),
            default_timeout: DEFAULT_TIMEOUT,
        }
    }
}

/// A REST request that is sent to the [`RequestService`] to be executed.
#[derive(Debug, Clone)]
pub struct Request<B> {
    request: hyper::Request<B>,
    timeout: Duration,
    service: RequestServiceHandle,
    account: Option<AccountNumber>,
    expected_status: &'static [hyper::StatusCode],
    /// Whether the request is sent and waits for its answer. Only kept if someone wants to know.
    unanswered: Option<Arc<AtomicBool>>,
}

impl<B: Body> Request<B> {
    fn new(request: hyper::Request<B>, service: RequestServiceHandle) -> Self {
        Self {
            request,
            timeout: DEFAULT_TIMEOUT,
            service,
            account: None,
            expected_status: &[],
            unanswered: None,
        }
    }

    /// Set the account number to obtain authentication for.
    ///
    /// If set, the [`RequestService`] may preempt this request with a request to fetch an access token.
    pub fn account(mut self, account: AccountNumber) -> Self {
        self.account = Some(account);
        self
    }

    /// Sets timeout for the request.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn expected_status(mut self, expected_status: &'static [hyper::StatusCode]) -> Self {
        self.expected_status = expected_status;
        self
    }

    /// Fail with [`Error::Unanswered`] if the request was sent but no answer came, whatever the
    /// reason. For requests that must not be mistaken for ones that did nothing.
    pub fn report_unanswered(mut self) -> Self {
        self.unanswered = Some(Arc::default());
        self
    }

    pub fn header<T: header::IntoHeaderName>(mut self, key: T, value: &str) -> Result<Self> {
        let header_value =
            http::HeaderValue::from_str(value).map_err(|_| Error::InvalidHeaderError)?;
        self.request.headers_mut().insert(key, header_value);
        Ok(self)
    }

    /// Returns the URI of the request
    pub fn uri(&self) -> &Uri {
        self.request.uri()
    }
}

/// Dispatch the [`Request`] to the [`RequestService`].
impl IntoFuture for Request<Full<Bytes>> {
    type Output = Result<Response<Incoming>>;

    // TODO: When ATPIT is stabilized, switch to `impl Future`
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + Sync>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.service.clone().dispatch(self).await })
    }
}

/// Successful result of a REST request
#[derive(Debug)]
pub struct Response<B> {
    response: hyper::Response<B>,
}

impl<B: Body + Unpin> Response<B>
where
    Error: From<<B as Body>::Error>,
{
    fn new(response: hyper::Response<B>) -> Self {
        Self { response }
    }

    pub fn status(&self) -> StatusCode {
        self.response.status()
    }

    pub fn headers(&self) -> &hyper::HeaderMap<HeaderValue> {
        self.response.headers()
    }

    pub async fn deserialize<T: serde::de::DeserializeOwned>(self) -> Result<T> {
        deserialize_body_inner(self.response).await
    }

    pub async fn body(self) -> Result<Vec<u8>> {
        Ok(BodyExt::collect(self.response).await?.to_bytes().to_vec())
    }

    pub async fn body_with_max_size(self, size_limit: usize) -> Result<Vec<u8>> {
        let mut data: Vec<u8> = vec![];
        let mut stream = self.response.into_data_stream();

        while let Some(chunk) = stream.next().await {
            data.extend(chunk?.chunk());
            if data.len() > size_limit {
                return Err(Error::BodyTooLarge);
            }
        }

        Ok(data)
    }
}

#[derive(serde::Deserialize)]
struct OldErrorResponse {
    pub code: String,
}

/// If `NewErrorResponse::type` is not defined it should default to "about:blank"
const DEFAULT_ERROR_TYPE: &str = "about:blank";
#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct NewErrorResponse {
    pub r#type: Option<String>,
}

#[derive(Clone)]
pub struct RequestFactory {
    service: RequestServiceHandle,
    default_timeout: Duration,
}

impl RequestFactory {
    pub fn request<B: Body + Default>(&self, path: &str, method: Method) -> Result<Request<B>> {
        Ok(Request::new(
            self.hyper_request(path, method, B::default())?,
            self.service.clone(),
        )
        .timeout(self.default_timeout))
    }

    #[duplicate_item(
        method    METHOD;
        [get]     [GET];
        [post]    [POST];
        [put]     [PUT];
        [delete]  [DELETE];
        [head]    [HEAD];
    )]
    pub fn method(&self, path: &str) -> Result<Request<Full<Bytes>>> {
        self.request(path, Method::METHOD)
    }

    pub fn post_json<S: serde::Serialize>(
        &self,
        path: &str,
        body: &S,
    ) -> Result<Request<Full<Bytes>>> {
        self.json_request(Method::POST, path, body)
    }

    pub fn post_json_bytes(&self, path: &str, body: Vec<u8>) -> Result<Request<Full<Bytes>>> {
        self.json_request_with_bytes(Method::POST, path, body)
    }

    pub fn put_json<S: serde::Serialize>(
        &self,
        path: &str,
        body: &S,
    ) -> Result<Request<Full<Bytes>>> {
        self.json_request(Method::PUT, path, body)
    }

    pub fn set_default_timeout(&mut self, timeout: Duration) {
        self.default_timeout = timeout;
    }

    fn json_request_with_bytes(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<Request<Full<Bytes>>> {
        let request = hyper_request_json_bytes(&self.service.host, path, method, body)?;
        Ok(Request::new(request, self.service.clone()).timeout(self.default_timeout))
    }

    fn json_request<S: serde::Serialize>(
        &self,
        method: Method,
        path: &str,
        body: &S,
    ) -> Result<Request<Full<Bytes>>> {
        let body = serde_json::to_vec(&body)?;
        self.json_request_with_bytes(method, path, body)
    }

    fn hyper_request<B>(&self, path: &str, method: Method, body: B) -> Result<http::Request<B>> {
        hyper_request(&self.service.host, path, method, body)
    }
}

pub(crate) fn hyper_request<B>(
    host: &str,
    path: &str,
    method: Method,
    body: B,
) -> Result<http::Request<B>> {
    let uri = Uri::builder().path_and_query(format!("/{path}")).build()?;
    let request = http::request::Builder::new()
        .method(method)
        .uri(uri)
        .header(header::USER_AGENT, HeaderValue::from_static(USER_AGENT))
        .header(header::ACCEPT, HeaderValue::from_static("application/json"))
        .header(
            header::HOST,
            HeaderValue::from_str(host).map_err(|_| Error::InvalidHeaderError)?,
        )
        .body(body)?;
    Ok(request)
}

pub(crate) fn hyper_request_json_bytes(
    host: &str,
    path: &str,
    method: Method,
    body: Vec<u8>,
) -> Result<http::Request<Full<Bytes>>> {
    let body = Full::new(Bytes::from(body));
    let mut request = hyper_request(host, path, method, body)?;

    let headers = request.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );

    Ok(request)
}

fn get_body_length<B>(response: &hyper::Response<B>) -> usize {
    response
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|header_value| header_value.to_str().ok())
        .and_then(|length| length.parse::<usize>().ok())
        .unwrap_or(0)
}

// TODO: replace Infallible with ! when Rust 1.100 is stabilized
pub(crate) async fn handle_error_response<B: Body>(
    response: hyper::Response<B>,
) -> Result<Infallible>
where
    Error: From<B::Error>,
{
    let status = response.status();
    let error_message = match status {
        hyper::StatusCode::METHOD_NOT_ALLOWED => "Method not allowed",
        status => match get_body_length(&response) {
            0 => status.canonical_reason().unwrap_or("Unexpected error"),
            _length => {
                return match response.headers().get("content-type") {
                    Some(content_type) if content_type == "application/problem+json" => {
                        // TODO: We should make sure we unify the new error format and the old
                        // error format so that they both produce the same Errors for the same
                        // problems after being processed.
                        let err: NewErrorResponse = deserialize_body_inner(response).await?;
                        // The new error type replaces the `code` field with the `type` field.
                        // This is what is used to programmatically check the error.
                        Err(Error::ApiError(
                            status,
                            err.r#type
                                .unwrap_or_else(|| String::from(DEFAULT_ERROR_TYPE)),
                        ))
                    }
                    _ => {
                        let err: OldErrorResponse = deserialize_body_inner(response).await?;
                        Err(Error::ApiError(status, err.code))
                    }
                };
            }
        },
    };
    Err(Error::ApiError(status, error_message.to_owned()))
}

async fn deserialize_body_inner<T, B>(response: hyper::Response<B>) -> Result<T>
where
    T: serde::de::DeserializeOwned,
    B: Body,
    Error: From<B::Error>,
{
    use http_body_util::BodyExt;

    let collected = BodyExt::collect(response).await?;
    let res = serde_json::from_slice(&collected.to_bytes())?;
    Ok(res)
}

#[derive(Clone)]
pub struct MullvadRestHandle {
    pub(crate) service: RequestServiceHandle,
    pub(crate) factory: RequestFactory,
    pub availability: ApiAvailability,
    pub sigsum_trusted_pubkeys: Vec<SigsumPublicKey>,
}

impl MullvadRestHandle {
    pub(crate) fn new(
        service: RequestServiceHandle,
        factory: RequestFactory,
        availability: ApiAvailability,
        sigsum_trusted_pubkeys: Vec<SigsumPublicKey>,
    ) -> Self {
        Self {
            service,
            factory,
            availability,
            sigsum_trusted_pubkeys,
        }
    }

    pub fn service(&self) -> RequestServiceHandle {
        self.service.clone()
    }
}

impl Deref for MullvadRestHandle {
    type Target = RequestFactory;
    fn deref(&self) -> &Self::Target {
        &self.factory
    }
}

impl DerefMut for MullvadRestHandle {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.factory
    }
}

macro_rules! impl_into_arc_err {
    ($ty:ty) => {
        impl From<$ty> for Error {
            fn from(error: $ty) -> Self {
                Error::from(Arc::from(error))
            }
        }
    };
}

impl_into_arc_err!(hyper::Error);
impl_into_arc_err!(serde_json::Error);
impl_into_arc_err!(http::Error);
impl_into_arc_err!(http::uri::InvalidUri);

#[cfg(test)]
mod test {
    use http::header::AUTHORIZATION;
    use mockito::Matcher;
    use std::{
        cell::Cell,
        future::poll_fn,
        net::Ipv4Addr,
        sync::{
            Mutex, TryLockError,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        task::{Context, Poll, Wake, Waker},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpSocket},
    };

    use super::*;
    use crate::proxy::ProxyConfig;

    const ACCOUNT: &str = "1111222233334444";
    const AUTH_TOKEN: &str = "supersecret";

    struct TestRoute<P> {
        prepare: P,
        io_guard: Mutex<()>,
        with_io_calls: AtomicUsize,
        retired: AtomicBool,
        notify: Notify,
    }

    impl<P> TestRoute<P> {
        fn new(prepare: P) -> Self {
            Self {
                prepare,
                io_guard: Mutex::new(()),
                with_io_calls: AtomicUsize::new(0),
                retired: AtomicBool::new(false),
                notify: Notify::new(),
            }
        }
    }

    impl<P> ConnectionRoute for TestRoute<P>
    where
        P: Fn(&TcpSocket, SocketAddr) -> io::Result<()> + Send + Sync,
    {
        fn with_io(&self, poll: &mut dyn FnMut()) -> io::Result<()> {
            self.with_io_calls.fetch_add(1, Ordering::Relaxed);
            let _guard = self.io_guard.lock().unwrap();
            if self.retired.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::NotConnected.into());
            }
            poll();
            Ok(())
        }

        fn prepare_tcp_socket(&self, socket: &TcpSocket, peer: SocketAddr) -> io::Result<()> {
            assert!(matches!(
                self.io_guard.try_lock(),
                Err(TryLockError::WouldBlock)
            ));
            (self.prepare)(socket, peer)
        }

        fn revoked(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            Box::pin(async {
                let notified = self.notify.notified();
                if !self.retired.load(Ordering::Relaxed) {
                    notified.await;
                }
            })
        }
    }

    fn test_connector(mode: ApiConnectionMode) -> HttpsConnector {
        HttpsConnector::new(
            mode,
            #[cfg(target_os = "android")]
            None,
            true, // disable_tls
        )
    }

    #[tokio::test]
    async fn scoped_connector_prepares_unconnected_socket_inside_route_guard() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let bound_addr = Mutex::new(None);
        let route = TestRoute::new(|socket: &TcpSocket, peer| {
            assert_eq!(peer, addr);
            // Binding cannot succeed after connect has assigned the source port.
            socket.bind((Ipv4Addr::LOCALHOST, 0).into())?;
            let previous = bound_addr.lock().unwrap().replace(socket.local_addr()?);
            assert!(previous.is_none());
            Ok(())
        });
        let mut connector = test_connector(ApiConnectionMode::Direct);
        let _connection = timeout(
            CONNECT_TIMEOUT,
            connector.connect(addr, "test.invalid", Some(&route)),
        )
        .await
        .unwrap()
        .unwrap();
        let (_, peer) = timeout(CONNECT_TIMEOUT, listener.accept())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(*bound_addr.lock().unwrap(), Some(peer));
    }

    #[tokio::test]
    async fn denied_scoped_connector_does_not_dial_direct_or_proxy_first_hop() {
        use talpid_types::net::proxy::Socks5Remote;

        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let first_hop = listener.local_addr().unwrap();
        let target = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        target.set_nonblocking(true).unwrap();
        let prepare_calls = AtomicUsize::new(0);
        let route = TestRoute::new(|_: &TcpSocket, peer| {
            assert_eq!(peer, first_hop);
            prepare_calls.fetch_add(1, Ordering::Relaxed);
            Err(io::ErrorKind::PermissionDenied.into())
        });
        let socks = ApiConnectionMode::Proxied(ProxyConfig::Socks5Remote(Socks5Remote {
            endpoint: first_hop,
            auth: None,
        }));
        let front = serde_json::from_value(serde_json::json!({
            "addr": first_hop,
            "front": "https://front.invalid",
            "proxy_host": "proxy.invalid",
            "session_key": "X-Test-Session",
        }))
        .unwrap();
        let domain_fronting = ApiConnectionMode::Proxied(ProxyConfig::DomainFronting(front));
        let target_addr = target.local_addr().unwrap();
        for (mode, addr) in [
            (ApiConnectionMode::Direct, first_hop),
            (socks, target_addr),
            (domain_fronting, target_addr),
        ] {
            let mut connector = test_connector(mode);
            let result = timeout(
                CONNECT_TIMEOUT,
                connector.connect(addr, "test.invalid", Some(&route)),
            )
            .await
            .unwrap();
            let Err(error) = result else {
                panic!("connector ignored preparation denial");
            };
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
            assert_eq!(
                target.accept().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        assert_eq!(prepare_calls.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn revoked_resolution_route_wakes_pending_connection_without_polling_it() {
        struct RecordedWake(AtomicBool);
        impl Wake for RecordedWake {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::Relaxed);
            }
        }

        let route = TestRoute::new(|_: &TcpSocket, _| unreachable!());
        let polls = Cell::new(0);
        let mut guarded = std::pin::pin!(on_route(
            Some(&route),
            poll_fn(|_| {
                polls.set(polls.get() + 1);
                Poll::<()>::Pending
            }),
        ));
        let woke = Arc::new(RecordedWake(AtomicBool::new(false)));
        let waker = Waker::from(woke.clone());
        let cx = &mut Context::from_waker(&waker);
        assert!(guarded.as_mut().poll(cx).is_pending());
        assert_eq!(polls.get(), 1);
        assert!(!woke.0.load(Ordering::Relaxed));

        route.retired.store(true, Ordering::Relaxed);
        route.notify.notify_waiters();
        assert!(
            woke.0.load(Ordering::Relaxed),
            "revocation did not wake the pending task"
        );
        let Poll::Ready(result) = guarded.as_mut().poll(cx) else {
            panic!("revocation did not cancel pending I/O");
        };
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotConnected);
        assert_eq!(polls.get(), 1);
        assert_eq!(route.with_io_calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn revoked_resolution_route_stops_connection_polls() {
        let route = TestRoute::new(|_: &TcpSocket, _| unreachable!());
        let polls = Cell::new(0);
        let mut guarded = std::pin::pin!(on_route(
            Some(&route),
            poll_fn(|_| {
                polls.set(polls.get() + 1);
                Poll::<()>::Pending
            }),
        ));
        assert!(futures::poll!(&mut guarded).is_pending());
        assert_eq!(polls.get(), 1);
        // Per-poll validation is still required if notification has not arrived yet.
        route.retired.store(true, Ordering::Relaxed);
        assert_eq!(
            guarded.await.unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(polls.get(), 1);
        assert_eq!(route.with_io_calls.load(Ordering::Relaxed), 2);
    }

    /// Resolve every host to a fixed address.
    struct MockResolver(SocketAddr);

    #[async_trait::async_trait]
    impl DnsResolver for MockResolver {
        async fn resolve(&self, _host: String) -> io::Result<Vec<SocketAddr>> {
            Ok(vec![self.0])
        }
    }

    /// A `Debug` response type to generate nice insta snapshots
    #[derive(Debug)]
    #[expect(dead_code)]
    struct MockResponse {
        status: StatusCode,
        headers: hyper::HeaderMap,
        body: serde_json::Value,
    }

    async fn setup() -> (RequestServiceHandle, mockito::ServerGuard) {
        let server = mockito::Server::new_async().await;

        let service = RequestService::spawn(
            "api.mullvad.net",
            ApiAvailability::default(),
            ApiConnectionMode::Direct,
            Arc::new(MockResolver(server.socket_address())),
            true, // disable_tls
        );

        (service, server)
    }

    // Use macros (instead of fns) for mock helpers to make insta snapshots work.
    macro_rules! mock_auth_token {
        ($server:expr, $expiry:expr) => {{
            let server: &mut mockito::ServerGuard = $server;
            let expiry: &str = $expiry;
            server
                .mock("POST", "/auth/v1/token")
                .match_body(format!("{{\"account_number\":\"{ACCOUNT}\"}}").as_str())
                .with_body_from_request(move |request| {
                    insta::assert_debug_snapshot!(request);
                    serde_json::json!({
                        "access_token": AUTH_TOKEN,
                        "expiry":expiry,
                    })
                    .to_string().into()
                })
                .expect(99) // don't unregister the handler after the first request
                .create()
        }};
    }

    macro_rules! mock_secret_ok {
        ($server:expr) => {{
            let server: &mut mockito::ServerGuard = $server;
            server
                .mock("GET", "/secret")
                .match_header(AUTHORIZATION, format!("Bearer {AUTH_TOKEN}").as_str())
                .with_status(200)
                .with_body_from_request(|request| {
                    insta::assert_debug_snapshot!(request);
                    r#"{"foo":"bar"}"#.to_string().into()
                })
                .expect(99) // don't unregister the handler after the first request
                .create()
        }};
    }

    /// Helper macro for dispatching a request, awaiting the response, and snapshotting them for testing.
    macro_rules! test_request {
        ($f:expr) => {
            async {
                let f = $f;
                let request: Request<Full<Bytes>> = f();
                let response = request.await.expect("get response");
                let (status, mut headers) = (response.status(), response.headers().clone());
                headers.remove("date"); // strip non-reproducible date header
                let body = response
                    .deserialize::<serde_json::Value>()
                    .await
                    .expect("deserialize");
                let mock_response = MockResponse {
                    status,
                    headers,
                    body,
                };
                insta::assert_debug_snapshot!(mock_response);
            }
        };
    }

    #[tokio::test]
    async fn basic_request() {
        let (service, mut server) = setup().await;
        let _mock = server
            .mock("GET", "/test")
            .with_body(r#"{"foo":"bar"}"#)
            .create();
        test_request!(|| service.request().get("test").unwrap()).await;
    }

    /// Test fetching auth token, and that the token is not reused when expired.
    #[tokio::test]
    async fn auth_evict() {
        let (service, mut server) = setup().await;

        // fetch an (expired) bearer token
        let mock_auth_token = mock_auth_token!(&mut server, "2000-01-01T00:00:00Z").expect(2);
        // route that requires a bearer token
        let mock_secret_ok = mock_secret_ok!(&mut server).expect(2);
        // route for when bearer token is not present
        let mock_forbidden = server.mock("GET", Matcher::Any).expect(0).create();

        for _ in 0..2 {
            test_request!(|| service
                .request()
                .get("secret")
                .unwrap()
                .account(ACCOUNT.into()))
            .await;
        }

        mock_auth_token.assert();
        mock_secret_ok.assert();
        mock_forbidden.assert();
    }

    /// Test fetching auth token, and that the token is reused between requests.
    #[tokio::test]
    async fn auth_reuse() {
        let (service, mut server) = setup().await;

        // 200 for fetching a bearer token
        let mock_auth_token = mock_auth_token!(&mut server, "2999-01-01T00:00:00Z").expect(1);
        // route that requires a bearer token
        let mock_secret_ok = mock_secret_ok!(&mut server).expect(2);
        // route for when bearer token is not present
        let mock_forbidden = server.mock("GET", Matcher::Any).expect(0).create();

        for _ in 0..2 {
            test_request!(|| service
                .request()
                .get("secret")
                .unwrap()
                .account(ACCOUNT.into()))
            .await;
        }

        mock_auth_token.assert();
        mock_secret_ok.assert();
        mock_forbidden.assert();
    }

    /// Starts a server that reads a request and then does what `answer` says.
    async fn serve_once(answer: Option<&'static [u8]>) -> RequestServiceHandle {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 1024];
            assert_ne!(stream.read(&mut buffer).await.unwrap(), 0);
            match answer {
                Some(answer) => stream.write_all(answer).await.unwrap(),
                None => pending().await,
            }
        });
        spawn_service(address)
    }

    fn spawn_service(address: SocketAddr) -> RequestServiceHandle {
        RequestService::spawn(
            "api.mullvad.net",
            ApiAvailability::default(),
            ApiConnectionMode::Direct,
            Arc::new(MockResolver(address)),
            true, // disable_tls
        )
    }

    fn deletion(service: &RequestServiceHandle) -> Request<Full<Bytes>> {
        let request = service.request().delete("test").unwrap();
        request.timeout(Duration::from_millis(500))
    }

    /// Nobody knows what the server did with a request that was sent and not answered.
    #[tokio::test]
    async fn unanswered_request() {
        // The answer does not come in time.
        let service = serve_once(None).await;
        let result = deletion(&service).report_unanswered().await;
        assert!(matches!(result, Err(Error::Unanswered)), "{result:?}");

        // The connection is closed instead of answering.
        let service = serve_once(Some(b"")).await;
        let result = deletion(&service).report_unanswered().await;
        assert!(matches!(result, Err(Error::Unanswered)), "{result:?}");

        // Nobody asked for the difference.
        let service = serve_once(None).await;
        let result = deletion(&service).await;
        assert!(matches!(result, Err(Error::TimeoutError)), "{result:?}");
    }

    /// The server did not get the request, or it said what happened.
    #[tokio::test]
    async fn answered_or_unsent_request() {
        let service = serve_once(Some(
            b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\n\r\n",
        ))
        .await;
        let result = deletion(&service).report_unanswered().await;
        assert!(matches!(result, Err(Error::ApiError(..))), "{result:?}");

        // Nothing listens there. The port stays taken, or another test could get it and listen.
        let silent = TcpSocket::new_v4().unwrap();
        silent.bind((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
        let address = silent.local_addr().unwrap();
        let result = deletion(&spawn_service(address)).report_unanswered().await;
        // Windows takes its time to refuse a connection.
        assert!(
            matches!(result, Err(Error::Connect(_) | Error::TimeoutError)),
            "{result:?}"
        );
        drop(silent);

        let service = serve_once(None).await;
        let result = deletion(&service)
            .account(ACCOUNT.into())
            .report_unanswered()
            .await;
        // Only the request for an access token was sent, not the deletion.
        assert!(matches!(result, Err(Error::TimeoutError)), "{result:?}");
    }
}
