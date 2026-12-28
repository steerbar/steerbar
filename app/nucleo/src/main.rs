//! Steerbar sin ventana: sirve la interfaz para abrirla en un navegador.
//!
//!     steerbar-nucleo [puerto]

use steerbar_nucleo::{Server, goodbye, side_job};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    if side_job() {
        return Ok(());
    }
    let port = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0);
    let server = Server::open(port, None).await?;
    println!("Steerbar está en marcha. Ábrelo en tu navegador:\n{}", server.url);
    let result = tokio::select! {
        r = server.run() => r,
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    goodbye();
    result
}
