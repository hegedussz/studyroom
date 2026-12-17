use std::sync::Arc;

use anyhow::Context;
use studyroom::{
    AppState,
    auth::Oidc,
    config::Config,
    db, maintenance,
    notify::{self, Mailer},
    rooms,
};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    // `studyroom healthcheck` – a distroless image-ben nincs curl/shell,
    // ezért a Docker HEALTHCHECK magát a binárist hívja.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck();
    }
    serve()
}

#[tokio::main]
async fn serve() -> anyhow::Result<()> {
    init_logging();

    let config = Config::from_env()?;
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    if config.demo_data {
        rooms::seed_demo(&pool).await?;
    }

    let mailer = Mailer::smtp(&config.smtp, config.oidc.base_url.clone())?;
    tokio::spawn(notify::run(pool.clone(), mailer));
    tokio::spawn(maintenance::run(pool.clone()));

    let app = studyroom::app(AppState {
        db: pool,
        oidc: Arc::new(Oidc::new(config.oidc)?),
    });

    let listener = TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("nem sikerült a {} címre bindolni", config.bind_addr))?;
    tracing::info!(addr = %config.bind_addr, "StudyRoom elindult");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// `LOG_FORMAT=json` – soronként egy JSON-objektum (NFR-6); különben olvasható szöveg.
fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("studyroom=info,tower_http=info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if std::env::var("LOG_FORMAT").is_ok_and(|v| v == "json") {
        builder.json().with_span_list(false).init();
    } else {
        builder.init();
    }
}

/// GET /readyz a helyi porton; 0-s kilépési kód, ha a válasz 200.
fn healthcheck() -> anyhow::Result<()> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    let port = std::env::var("BIND_ADDR")
        .ok()
        .and_then(|a| a.parse::<SocketAddr>().ok())
        .map_or(8080, |a| a.port());
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let timeout = Duration::from_secs(3);

    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.write_all(b"GET /readyz HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
    let mut buf = [0u8; 32];
    let n = stream.read(&mut buf)?;
    let status_line = String::from_utf8_lossy(&buf[..n]);
    anyhow::ensure!(
        status_line.starts_with("HTTP/1.0 200") || status_line.starts_with("HTTP/1.1 200"),
        "readyz nem 200: {}",
        status_line.lines().next().unwrap_or_default()
    );
    Ok(())
}

/// Ctrl+C vagy SIGTERM (pl. `docker stop`) esetén a folyamatban lévő kérések még lefutnak.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Ctrl+C kezelő telepítése");
    };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM kezelő telepítése")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("leállítás…");
}
