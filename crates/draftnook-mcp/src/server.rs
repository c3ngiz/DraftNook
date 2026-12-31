//! Lets agents with the token in, and nobody else.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::sync::oneshot;

use crate::queue::{Change, Design, Job, Queue};
use crate::tools::Tools;

/// Room for a picture of 10 MB, which needs a third more as Base64.
const MAX_REQUEST_BYTES: usize = 14 * 1024 * 1024;

/// Runs until it is dropped. That also ends all connections.
pub struct Server {
    address: SocketAddr,
    jobs: Receiver<Job>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Listens on this computer only. `wake` is called when there is a request for
    /// `answer`. Port 0 takes any free one.
    pub fn start(
        port: u16,
        token: &str,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        // An empty token would let everybody in.
        if token.is_empty() {
            return Err(io::Error::other("the token is empty"));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let (sender, jobs) = mpsc::channel();
        let queue = Queue {
            jobs: sender,
            wake: Arc::new(wake),
        };
        let router = router(queue, token);
        let (stop, stopped) = oneshot::channel();
        // One thread is enough, because all real work happens in the app.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let thread = thread::spawn(move || {
            runtime.block_on(async {
                let serve = async {
                    let listener = tokio::net::TcpListener::from_std(listener)?;
                    axum::serve(listener, router).await
                };
                // Whatever ends first. The end of the runtime then closes all connections.
                tokio::select! {
                    _ = serve => {}
                    _ = stopped => {}
                }
            });
        });
        Ok(Self {
            address,
            jobs,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// The address for the settings of an agent.
    pub fn url(&self) -> String {
        format!("http://{}/mcp", self.address)
    }

    /// The one for new connections. Its two tools can do the same as all those of `url`, and
    /// need the fewest tokens.
    pub fn script_url(&self) -> String {
        format!("{}/script", self.url())
    }

    /// Does what agents have asked for. Returns the changes, or `None` if nobody has asked.
    pub fn answer(&self, mut design: Option<Design>) -> Option<Vec<Change>> {
        let count = self.jobs.try_iter().map(|job| job(design.as_mut())).count();
        let changes = design.map(|design| design.changes);
        (count > 0).then(|| changes.unwrap_or_default())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn router(queue: Queue, token: &str) -> Router {
    // Without sessions, a restart of the app does not disturb an agent.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_REQUEST_BYTES)
        // Off by default. It keeps out the websites in the browser of the user.
        .enforce_origin_validation();
    let tools = Tools::new(queue);
    let serve = |tools: Tools| {
        StreamableHttpService::new(
            move || Ok(tools.clone()),
            Arc::new(NeverSessionManager::default()),
            config.clone(),
        )
    };
    let expected: Arc<str> = format!("Bearer {token}").into();
    Router::new()
        .route_service("/mcp/agent", serve(tools.agents()))
        .route_service("/mcp/scene", serve(tools.scenes()))
        .route_service("/mcp/script", serve(tools.scripts()))
        .route_service("/mcp", serve(tools))
        .layer(middleware::from_fn_with_state(expected, check_token))
}

async fn check_token(State(expected): State<Arc<str>>, request: Request, next: Next) -> Response {
    let given = request.headers().get(header::AUTHORIZATION);
    if given.is_some_and(|given| is_same(given.as_bytes(), expected.as_bytes())) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

/// Always looks at every byte. Otherwise the time that it takes would tell how much of a
/// guessed token is right.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    let differences = a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b));
    a.len() == b.len() && differences == 0
}

/// 32 random bytes from the system, as text.
pub fn new_token() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
