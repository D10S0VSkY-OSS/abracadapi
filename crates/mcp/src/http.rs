//! The same tools over HTTP, for agents on other machines.

use std::{convert::Infallible, net::SocketAddr, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{AUTHORIZATION, HeaderValue, WWW_AUTHENTICATE},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use tokio::net::TcpListener;

use crate::server::Server;

type Answer = Response<BoxBody<Bytes, Infallible>>;
type Service = StreamableHttpService<Arc<Server>, NeverSessionManager>;

/// Where to listen, and what a client has to show.
#[derive(Debug, Clone)]
pub struct Door {
    pub address: SocketAddr,
    /// Whoever reaches the server acts with the credentials of the API, so without a token it
    /// only listens on this machine.
    pub token: Option<String>,
}

pub(crate) async fn serve(server: Server, door: Door) -> Result<()> {
    if door.token.is_none() && !door.address.ip().is_loopback() {
        bail!(
            "{}: other machines can only come in with a token (--help says where it goes)",
            door.address
        );
    }
    let listener = TcpListener::bind(door.address).await;
    let listener = listener.with_context(|| format!("cannot listen on {}", door.address))?;
    eprintln!("MCP on http://{}/mcp", listener.local_addr()?);
    let service = Arc::new(service(server, door.token.is_some()));
    let token: Option<Arc<str>> = door.token.map(Into::into);
    tokio::select! {
        done = listen(&listener, &service, &token) => done,
        done = stop() => done,
    }
}

fn service(server: Server, has_token: bool) -> Service {
    // Each call stands alone, so there may be several copies behind a load balancer. No page of
    // a browser may call: they always say their origin, and none is allowed.
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .enforce_origin_validation();
    // The name of the host is checked against pages that pretend to be this machine. They do
    // not have the token.
    if has_token {
        config = config.disable_allowed_hosts();
    }
    let server = Arc::new(server);
    StreamableHttpService::new(move || Ok(Arc::clone(&server)), Arc::default(), config)
}

async fn listen(
    listener: &TcpListener,
    service: &Arc<Service>,
    token: &Option<Arc<str>>,
) -> Result<()> {
    loop {
        // One connection that fails, or too many files open, does not stop the others.
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let (service, token) = (Arc::clone(service), token.clone());
        tokio::spawn(async move {
            let answer = service_fn(move |request| {
                let (service, token) = (Arc::clone(&service), token.clone());
                async move { Ok::<_, Infallible>(answer(&service, token.as_deref(), request).await) }
            });
            let mut connection = http1::Builder::new();
            connection.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(30));
            let _ = connection.serve_connection(TokioIo::new(stream), answer).await;
        });
    }
}

async fn answer(service: &Service, token: Option<&str>, request: Request<Incoming>) -> Answer {
    match request.uri().path() {
        "/health" => return plain(StatusCode::OK, "ok"),
        "/mcp" => {}
        _ => return plain(StatusCode::NOT_FOUND, "the tools are in /mcp"),
    }
    let given = request.headers().get(AUTHORIZATION).and_then(|value| value.to_str().ok());
    if token.is_some_and(|token| !is_given(token, given)) {
        let mut refused = plain(StatusCode::UNAUTHORIZED, "the token is missing or is not valid");
        refused.headers_mut().insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return refused;
    }
    service.handle(request).await
}

/// Takes the same time wherever the first difference is.
fn is_given(token: &str, given: Option<&str>) -> bool {
    let given = given.and_then(|text| text.split_once(' '));
    let given = given.filter(|(word, _)| word.eq_ignore_ascii_case("bearer"));
    let given = given.map(|(_, given)| given.trim()).unwrap_or_default();
    let differences = token.bytes().zip(given.bytes()).fold(0, |all, (a, b)| all | (a ^ b));
    token.len() == given.len() && differences == 0
}

fn plain(status: StatusCode, text: &'static str) -> Answer {
    let mut answer = Response::new(Full::new(Bytes::from_static(text.as_bytes())).boxed());
    *answer.status_mut() = status;
    answer
}

/// In a container nobody else ends the program when it is asked to stop.
async fn stop() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate())?;
        tokio::select! {
            done = tokio::signal::ctrl_c() => done?,
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}
