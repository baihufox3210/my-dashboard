mod app;
mod assets;
mod config;
mod db;
mod eggs;
mod error;
mod faces;
mod figures;
mod geo;
mod http;
mod import;
mod jobs;
mod library;
mod media;
mod pages;
mod uploads;
mod wallpaper;

use app::App;
use config::Config;
use db::Db;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "\
用法：baihu [指令]

  serve          啟動網站（沒有指令時也是）
  check          檢查設定、資料庫和舊資料，不改動任何東西
  import         把舊版的 JSON 和 analytics.sqlite 匯入資料庫
  backup [檔案]  備份資料庫，預設放在 data/backups/
  version        顯示版本";

type Outcome = Result<(), String>;

/// Such as `2.0.0 (1a2b3c4d5e6f)`. The commit is only known when the build is told.
fn version() -> String {
    let commit = option_env!("BAIHU_COMMIT").filter(|commit| !commit.is_empty());
    commit.map_or_else(|| env!("CARGO_PKG_VERSION").into(), |commit| format!("{} ({commit})", env!("CARGO_PKG_VERSION")))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    // Commands say themselves what matters. `lofty` complains about details of songs.
    let level = if matches!(words[..], [] | ["serve"]) { "info,lofty=error" } else { "error" };
    let level = tracing_subscriber::EnvFilter::try_from_env("BAIHU_LOG").unwrap_or_else(|_| level.into());
    let log = tracing_subscriber::fmt().with_env_filter(level).with_target(false).with_writer(std::io::stderr);
    // systemd adds the time itself.
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        log.without_time().with_ansi(false).init()
    } else {
        log.init()
    }

    let outcome = match words[..] {
        [] | ["serve"] => serve(),
        ["check"] => check(),
        ["import"] => import(),
        ["backup"] => backup(None),
        ["backup", target] => backup(Some(target)),
        ["version" | "--version" | "-V"] => {
            println!("baihu {}", version());
            Ok(())
        }
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("看不懂「{}」。\n\n{USAGE}", words.join(" "))),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn open() -> Result<(Config, Db), String> {
    let config = Config::load()?;
    let db = Db::open(&config.database()).map_err(|error| format!("打不開資料庫 {}：{error}", config.database().display()))?;
    Ok((config, db))
}

fn import_once(config: &Config, db: &Db) -> Outcome {
    if import::done(db).map_err(|error| error.to_string())? {
        return Ok(());
    }
    let summary = import::run(config, db).map_err(|error| format!("舊資料匯入失敗，資料庫沒有任何改動：{error}"))?;
    println!("舊資料匯入完成。\n{summary}");
    Ok(())
}

fn import() -> Outcome {
    let (config, db) = open()?;
    if import::done(&db).map_err(|error| error.to_string())? {
        println!("之前已經匯入過了，沒有再做一次。");
        return Ok(());
    }
    import_once(&config, &db)
}

fn check() -> Outcome {
    let config = Config::load()?;
    config.check_admin()?;
    println!("設定沒問題：會在 {} 提供服務，資料在 {}。", config.address, config.data.display());
    let directory = std::env::temp_dir().join(format!("baihu-check-{}", uuid::Uuid::new_v4()));
    let result = rehearse(&config, &directory);
    let _ = std::fs::remove_dir_all(&directory);
    result
}

/// Tries everything the start of the site does, on a copy.
fn rehearse(config: &Config, directory: &std::path::Path) -> Outcome {
    let text = |error: error::Error| error.to_string();
    let copy = directory.join("baihu.db");
    let exists = config.database().exists();
    if exists {
        db::copy(&config.database(), &copy).map_err(text)?;
    }
    let db = Db::open(&copy).map_err(text)?;
    if exists && import::done(&db).map_err(text)? {
        println!("資料庫沒問題。");
    } else {
        println!("試著匯入舊資料（在暫存的資料庫裡）：\n{}", import::run(config, &db).map_err(text)?);
    }
    let app = App::open(config.clone(), db).map_err(text)?;
    let library = app.library();
    println!("可以公開的內容：文章 {} 篇、作品 {} 件。", library.articles.len(), library.projects.len());
    println!("訪客位置資料庫：{}", if app.geo.available() { "有" } else { "沒有，只會用 Cloudflare 提供的地區" });
    if app.github_may_be_private() {
        println!("GitHub 登入：用的是 GitHub App。還沒公開的話只有你自己能登入，要到它的 Advanced 按 Make public。");
    }
    Ok(())
}

fn backup(target: Option<&str>) -> Outcome {
    let config = Config::load()?;
    if !config.database().exists() {
        return Err(format!("還沒有資料庫可以備份：{} 不存在。", config.database().display()));
    }
    let target = target.map_or_else(|| jobs::backup_name(&config, now()), Into::into);
    db::copy(&config.database(), &target).map_err(|error| error.to_string())?;
    println!("備份在 {}", target.display());
    Ok(())
}

fn serve() -> Outcome {
    let (config, db) = open()?;
    config.check_admin()?;
    import_once(&config, &db)?;
    let address = config.address;
    let app = App::open(config, db).map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|error| error.to_string())?;
    runtime.block_on(run(Arc::new(app), address)).map_err(|error| format!("無法在 {address} 提供服務：{error}"))
}

async fn run(app: Arc<App>, address: SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!("listening on http://{address}");
    let jobs = tokio::spawn(jobs::run(app.clone()));
    tokio::spawn(wallpaper::prepare(app.clone()));
    let service = http::router(app).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).with_graceful_shutdown(stopped()).await?;
    jobs.abort();
    tracing::info!("stopped");
    Ok(())
}

/// Waits for Ctrl+C, or for systemd to ask.
async fn stopped() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = interrupt => {}, () = terminate => {} }
}

#[cfg(test)]
mod testing;
