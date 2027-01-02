// A host starts this program without a console, and Windows would open a window for a console program.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod changes;
mod library;
mod search;
mod server;

use rmcp::{transport::stdio, ServiceExt};
use std::time::Duration;

/// Nothing tells it of new papers, or that the app was closed.
const LOOKS_AGAIN: Duration = Duration::from_secs(30);

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        None => {}
        // For the installer.
        Some("fetch") => return Ok(library::fetch_models(arguments).await?),
        // While the installer is built.
        Some("installer") => {
            let file = arguments.next().ok_or("installer needs a file to write")?;
            return Ok(library::describe_models(&file).await?);
        }
        Some(other) => {
            return Err(format!("there is no command {other}, only fetch and installer").into())
        }
    }
    tokio::spawn(async {
        loop {
            // The library may not be there yet, or be in use.
            if let Err(e) = library::read_papers().await {
                eprintln!("the papers could not be read: {e}");
            }
            tokio::time::sleep(LOOKS_AGAIN).await;
        }
    });
    server::Server::default()
        .serve(stdio())
        .await?
        .waiting()
        .await?;
    underscore_core::pdf::unfinished::leave();
    // Not to wait for the page that is being read.
    std::process::exit(0)
}
