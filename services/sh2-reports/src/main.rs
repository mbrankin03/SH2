//! CLI entrypoint for `sh2-reports` (`SH2-313`).
//!
//! Subcommands:
//! - `serve` (default): starts the HTTP server with graceful `SIGTERM`/`SIGINT` drain.
//! - `keygen`: prints a fresh `age` X25519 keypair (public key for client, private key for server).
//! - `token-create <label>`: generates a 256-bit revocable ingest token and stores its HMAC in SQLite.
//! - `token-revoke <prefix>`: revokes an ingest token immediately by its 8-char prefix.
//! - `token-list`: lists all active and revoked ingest tokens.

use std::sync::Arc;
use std::time::Duration;

use sh2_reports::config::ServerConfig;
use sh2_reports::crypto::{
    generate_ingest_token, generate_keypair, hash_token_hmac, load_identity,
};
use sh2_reports::db::{ReportIndex, SqliteIndex};
use sh2_reports::rate_limit::SlidingWindowLimiter;
use sh2_reports::routes::{build_router, now_iso8601, AppState};
use sh2_reports::storage::LocalFsStore;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "sh2_reports=info,tower_http=info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");

    match cmd {
        "keygen" => {
            let kp = generate_keypair();
            println!("# SH2-313 age X25519 keypair");
            println!("# Public key (embed in client / SH2_REPORT_PUBKEY):");
            println!("PUBLIC_KEY={}", kp.public_key);
            println!("# Private key (store ONLY on server with chmod 0600):");
            println!("{}", *kp.private_key);
            Ok(())
        }
        "token-create" => {
            let label = args.get(1).map(String::as_str).unwrap_or("playtester");
            let cfg = ServerConfig::from_env()?;
            let db = SqliteIndex::open(&cfg.db_path)?;
            let (token, prefix) = generate_ingest_token();
            let digest = hash_token_hmac(&cfg.token_pepper, &token);
            let now = now_iso8601();
            db.insert_token(label, &prefix, &digest, &now)?;
            println!("TOKEN_LABEL={label}");
            println!("TOKEN_PREFIX={prefix}");
            println!("TOKEN_SECRET={token}");
            println!("# Store TOKEN_SECRET safely; only its keyed HMAC is saved in SQLite.");
            Ok(())
        }
        "token-revoke" => {
            let Some(prefix) = args.get(1) else {
                return Err("usage: sh2-reports token-revoke <prefix>".into());
            };
            let cfg = ServerConfig::from_env()?;
            let db = SqliteIndex::open(&cfg.db_path)?;
            let revoked = db.revoke_token_by_prefix(prefix, &now_iso8601())?;
            if revoked {
                println!("Revoked token prefix '{prefix}'.");
            } else {
                println!("No active token found with prefix '{prefix}'.");
            }
            Ok(())
        }
        "token-list" => {
            let cfg = ServerConfig::from_env()?;
            let db = SqliteIndex::open(&cfg.db_path)?;
            for t in db.list_tokens()? {
                let status = t.revoked_at.as_deref().unwrap_or("ACTIVE");
                println!("#{:<3} prefix={} label={} created={} status={}", t.id, t.prefix, t.label, t.created_at, status);
            }
            Ok(())
        }
        "serve" => run_server().await,
        other => Err(format!("unknown subcommand '{other}' (expected: serve, keygen, token-create, token-revoke, token-list)").into()),
    }
}

async fn run_server() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = ServerConfig::from_env()?;
    let db = Arc::new(SqliteIndex::open(&cfg.db_path)?);
    let store = Arc::new(LocalFsStore::new(
        cfg.blobs_dir.clone(),
        cfg.max_storage_bytes,
    )?);
    let identity = load_identity(
        cfg.private_key_inline.as_ref(),
        cfg.private_key_file.as_deref(),
    )?;
    if identity.is_none() {
        tracing::warn!("No PRIVATE_KEY_FILE/SH2_PRIVATE_KEY configured; server will store encrypted blobs without live metadata decryption");
    }

    let rate_limiter = SlidingWindowLimiter::new(cfg.rate_limit_per_min, Duration::from_secs(60));
    let bind_addr = cfg.bind_addr;

    let state = Arc::new(AppState {
        config: cfg,
        store,
        db,
        identity,
        rate_limiter,
    });

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    tracing::info!(%bind_addr, "sh2-reports listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("sh2-reports drained cleanly");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
