//! One bounded HTTPS exchange under an exact, already-authorized Android route.

use crate::{
    ConnectionRoute, ResolvedDns,
    https_client::{connect_weather, on_route},
};
use flate2::read::MultiGzDecoder;
use http::{Request, Uri, header, uri::Scheme};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::{body::Bytes, client::conn::http1};
use std::{future::Future, io, io::Read as _, time::Duration};
use tokio::time::{Instant, timeout_at};

const MAX_BODY: usize = 64 * 1024;
const MAX_URI: usize = 4 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

/// Deliberately does not implement Debug: the URL may contain coordinates or a custom query.
pub struct WeatherRequest(Uri);

impl WeatherRequest {
    pub fn new(url: &str) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "Invalid weather URL");
        if url.len() > MAX_URI || url.contains('#') {
            return Err(invalid());
        }
        let uri: Uri = url.parse().map_err(|_| invalid())?;
        let authority = uri.authority().ok_or_else(invalid)?;
        let explicit_port = authority.as_str() != authority.host();
        if uri.scheme() != Some(&Scheme::HTTPS)
            || authority.host().is_empty()
            || authority.as_str().contains('@')
            || (explicit_port && !authority.port_u16().is_some_and(|port| port > 0))
        {
            return Err(invalid());
        }
        Ok(Self(uri))
    }

    /// The deadline includes resolution. No proxy, redirect, cache, or unguarded retry.
    pub async fn fetch<F>(self, resolve: impl FnOnce(String) -> F) -> io::Result<String>
    where
        F: Future<Output = io::Result<ResolvedDns>>,
    {
        let deadline = Instant::now() + TIMEOUT;
        timeout_at(deadline, self.fetch_inner(resolve, deadline))
            .await
            .map_err(|_| io::ErrorKind::TimedOut)?
    }

    async fn fetch_inner<F>(
        self,
        resolve: impl FnOnce(String) -> F,
        deadline: Instant,
    ) -> io::Result<String>
    where
        F: Future<Output = io::Result<ResolvedDns>>,
    {
        let authority = self.0.authority().expect("validated authority");
        let host = authority
            .host()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let resolved = resolve(host.to_owned()).await?;
        let route = resolved.route.ok_or(io::ErrorKind::NotConnected)?;
        let port = authority.port_u16().unwrap_or(443);
        let mut addresses = resolved.addresses.into_iter();
        let mut last_error = io::ErrorKind::NotFound.into();
        let stream = loop {
            let Some(mut addr) = addresses.next() else {
                return Err(last_error);
            };
            let now = Instant::now();
            let remaining = deadline.saturating_duration_since(now);
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let attempt_deadline = now + remaining.div_f64((addresses.len() + 1) as f64);
            addr.set_port(port);
            match timeout_at(
                attempt_deadline,
                connect_weather(addr, host, route.as_ref()),
            )
            .await
            {
                Ok(Ok(stream)) => break stream,
                Ok(Err(error)) => last_error = error,
                Err(_) => last_error = io::ErrorKind::TimedOut.into(),
            }
        };

        // An HTTP failure must not retry the request on another address.
        let request = Request::get(self.0.path_and_query().map_or("/", |value| value.as_str()))
            .header(header::HOST, authority.as_str())
            .header(header::USER_AGENT, "LocalForecast/1.0")
            .header(header::ACCEPT, "application/json")
            .header(header::ACCEPT_ENCODING, "gzip")
            .header(header::CONNECTION, "close")
            .body(Empty::<Bytes>::new())
            .map_err(io::Error::other)?;
        exchange(stream, request, route.as_ref()).await
    }
}

async fn exchange(
    stream: impl hyper::rt::Read + hyper::rt::Write + Unpin,
    request: Request<Empty<Bytes>>,
    route: &dyn ConnectionRoute,
) -> io::Result<String> {
    on_route(Some(route), async {
        let (mut sender, connection) = http1::Builder::new()
            .max_buf_size(MAX_BODY)
            .handshake(stream)
            .await
            .map_err(io::Error::other)?;
        let receive = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(io::Error::other)?;
            if !response.status().is_success() {
                return Err(io::Error::other("Weather service refused the request"));
            }
            let encoding = match response.headers().get(header::CONTENT_ENCODING) {
                None => false,
                Some(value) if value == "identity" => false,
                Some(value) if value == "gzip" => true,
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Weather encoding",
                    ));
                }
            };
            let body = Limited::new(response.into_body(), MAX_BODY)
                .collect()
                .await
                .map_err(io::Error::other)?
                .to_bytes();
            decode_weather_body(&body, encoding)
        };
        let (body, ()) = tokio::try_join!(receive, async {
            connection.await.map_err(io::Error::other)
        })?;
        Ok(body)
    })
    .await?
}

fn decode_weather_body(body: &[u8], gzip: bool) -> io::Result<String> {
    if body.len() > MAX_BODY {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut decoded = Vec::new();
    if gzip {
        MultiGzDecoder::new(body)
            .take((MAX_BODY + 1) as u64)
            .read_to_end(&mut decoded)?;
    } else {
        decoded.extend_from_slice(body);
    }
    if decoded.len() > MAX_BODY {
        return Err(io::ErrorKind::InvalidData.into());
    }
    String::from_utf8(decoded).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write as _,
        net::SocketAddr,
        pin::Pin,
        sync::{Arc, Mutex},
    };
    use tokio::net::TcpSocket;

    struct RecordingRoute(Arc<Mutex<Vec<SocketAddr>>>);

    impl ConnectionRoute for RecordingRoute {
        fn with_io(&self, poll: &mut dyn FnMut()) -> io::Result<()> {
            poll();
            Ok(())
        }

        fn prepare_tcp_socket(&self, _: &TcpSocket, peer: SocketAddr) -> io::Result<()> {
            self.0.lock().unwrap().push(peer);
            Err(io::ErrorKind::ConnectionRefused.into())
        }

        fn revoked(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            Box::pin(std::future::pending())
        }
    }

    #[test]
    fn weather_requires_an_absolute_https_url_without_credentials() {
        for url in [
            "",
            "/forecast",
            "http://example.com/",
            "file:///etc/hosts",
            "https:///forecast",
            "https://name:secret@example.com/",
            "https://example.com:0/",
            "https://example.com:65536/",
            "https://example.com/#fragment",
        ] {
            assert!(WeatherRequest::new(url).is_err(), "{url}");
        }
        assert!(WeatherRequest::new("https://example.com/forecast?x=1").is_ok());
    }

    #[test]
    fn weather_body_cap_covers_decoded_gzip_and_identity() {
        for length in [MAX_BODY, MAX_BODY + 1] {
            let body = vec![b'a'; length];
            assert_eq!(
                decode_weather_body(&body, false).is_ok(),
                length == MAX_BODY
            );

            let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gzip.write_all(&body).unwrap();
            let message = gzip.finish().unwrap();
            assert_eq!(
                decode_weather_body(&message, true).is_ok(),
                length == MAX_BODY
            );
        }
    }

    #[tokio::test]
    async fn weather_cannot_connect_with_an_unscoped_dns_result() {
        let request = WeatherRequest::new("https://example.com/").unwrap();
        let error = request
            .fetch(|_| async {
                Ok(ResolvedDns {
                    addresses: vec!["127.0.0.1:1".parse().unwrap()],
                    route: None,
                })
            })
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotConnected);
    }

    #[tokio::test]
    async fn weather_tries_resolved_addresses_in_order_on_the_same_route() {
        let attempted = Arc::new(Mutex::new(Vec::new()));
        let route = RecordingRoute(Arc::clone(&attempted));
        let request = WeatherRequest::new("https://example.com:8443/forecast").unwrap();
        let result = request
            .fetch(|host| async move {
                assert_eq!(host, "example.com");
                Ok(ResolvedDns {
                    addresses: vec!["[::1]:0".parse().unwrap(), "127.0.0.1:0".parse().unwrap()],
                    route: Some(Box::new(route)),
                })
            })
            .await;

        assert!(result.is_err());
        let expected = [
            "[::1]:8443".parse::<SocketAddr>().unwrap(),
            "127.0.0.1:8443".parse().unwrap(),
        ];
        assert_eq!(attempted.lock().unwrap().as_slice(), expected.as_slice());
    }
}
