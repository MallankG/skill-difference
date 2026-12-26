//! Starts the server and opens the page.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use skill_difference::app::App;
use skill_difference::error::{Code, Error, Result};
use skill_difference::server::Server;
use skill_difference::{release, system};

/// Work that started before Ctrl+C gets this long to finish.
const PATIENCE: Duration = Duration::from_secs(10);

pub fn serve(app: App, port: u16, open: bool, json: bool) -> Result<()> {
    let app = Arc::new(app);
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|error| Error::new(Code::Io, format!("Could not start: {error}")))?;
    let result = runtime.block_on(run(app, port, open, json));
    runtime.shutdown_timeout(PATIENCE);
    result
}

async fn run(app: Arc<App>, port: u16, open: bool, json: bool) -> Result<()> {
    let server = Server::bind(app.clone(), port).await?;
    let address = server.address();
    if json {
        println!("{}", json!({ "address": address }));
    } else {
        println!("Skill Difference is open at\n\n  {address}\n\nPress Ctrl+C to stop.");
    }
    // Asking GitHub must not make anybody wait.
    std::thread::spawn(move || release::check_if_due(&app));
    if open && system::open_address(&address).is_err() {
        eprintln!("Could not open a browser. Open the address yourself.");
    }

    let mut answering = tokio::spawn(server.run(stop_signal()));
    tokio::select! {
        result = &mut answering => result.unwrap_or_else(|error| {
            Err(Error::new(Code::Io, format!("The server stopped: {error}")))
        }),
        // An open browser tab must not keep the program alive.
        _ = async { stop_signal().await; tokio::time::sleep(PATIENCE).await } => Ok(()),
    }
}

async fn stop_signal() {
    if tokio::signal::ctrl_c().await.is_err() {
        // Without the signal, the system stops the program its own way.
        std::future::pending::<()>().await;
    }
}
