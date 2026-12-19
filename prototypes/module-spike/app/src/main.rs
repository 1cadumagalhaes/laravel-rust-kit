//! Application entry point.
//!
//! With a command argument (`cargo run -- migrate`) it runs that command. With none it serves
//! the application on `SERVER_HOST`:`SERVER_PORT`, defaulting to `127.0.0.1:18003`.

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().len() > 1 {
        return app::configure().run();
    }

    serve()
}

fn serve() -> ExitCode {
    let host = std::env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = std::env::var("SERVER_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(18003);

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("failed to start the async runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    let application = app::configure().create();

    runtime.block_on(async move {
        match application.serve((host.as_str(), port)).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("the server stopped: {error}");
                ExitCode::FAILURE
            }
        }
    })
}
