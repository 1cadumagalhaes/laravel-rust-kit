//! An in-process SMTP server for the transport tests.
//!
//! It speaks just enough ESMTP for `lettre` to deliver a message over plaintext: greeting,
//! `EHLO`, `MAIL FROM`, `RCPT TO`, `DATA`, `RSET`, `NOOP`, `AUTH PLAIN`, and `QUIT`. Nothing
//! leaves the machine, so the tests need no Docker and no external relay.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// How the stub answers. `Default` is a plain stub that rejects nothing and advertises neither
/// `STARTTLS` nor `AUTH`.
#[derive(Debug, Clone, Default)]
pub struct StubOptions {
    /// Answer `550 5.1.1 Mailbox unavailable` to every `RCPT TO`.
    pub reject_recipients: bool,
    /// Advertise `STARTTLS` in `EHLO`, to prove the client refuses a plaintext downgrade when it
    /// is absent.
    pub advertise_starttls: bool,
    /// Advertise `AUTH PLAIN`, so a credentialed client can authenticate.
    pub advertise_auth: bool,
}

/// What the stub saw: every command line, and every message body.
#[derive(Debug, Default)]
pub struct Transcript {
    commands: Vec<String>,
    messages: Vec<String>,
}

impl Transcript {
    /// The command lines, in order, with their CRLF removed.
    pub fn commands(&self) -> &[String] {
        &self.commands
    }

    /// The message bodies received after `DATA`, in order.
    pub fn messages(&self) -> &[String] {
        &self.messages
    }

    /// The commands that start with `prefix`, ignoring case.
    pub fn commands_starting_with(&self, prefix: &str) -> Vec<&str> {
        let prefix = prefix.to_ascii_lowercase();
        self.commands
            .iter()
            .map(String::as_str)
            .filter(|command| command.to_ascii_lowercase().starts_with(&prefix))
            .collect()
    }

    /// Whether any command starts with `prefix`, ignoring case.
    pub fn has_command(&self, prefix: &str) -> bool {
        !self.commands_starting_with(prefix).is_empty()
    }
}

/// A plaintext SMTP server listening on an ephemeral loopback port.
pub struct SmtpStub {
    port: u16,
    transcript: Arc<Mutex<Transcript>>,
    listener: JoinHandle<()>,
}

impl SmtpStub {
    /// Start a stub that accepts one message per `DATA` and rejects nothing.
    pub async fn start() -> Self {
        Self::start_with(StubOptions::default()).await
    }

    /// Start a stub that answers the way `options` says.
    pub async fn start_with(options: StubOptions) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("the stub binds an ephemeral loopback port");
        let port = listener
            .local_addr()
            .expect("the stub has a local address")
            .port();
        let transcript = Arc::new(Mutex::new(Transcript::default()));

        let shared = Arc::clone(&transcript);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let transcript = Arc::clone(&shared);
                let options = options.clone();
                tokio::spawn(async move {
                    let _ = serve(socket, &transcript, &options).await;
                });
            }
        });

        Self {
            port,
            transcript,
            listener: handle,
        }
    }

    /// The port the stub listens on.
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Everything the stub has seen so far.
    pub fn transcript(&self) -> std::sync::MutexGuard<'_, Transcript> {
        self.transcript.lock().expect("the transcript is not poisoned")
    }
}

impl Drop for SmtpStub {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

async fn serve(
    socket: TcpStream,
    transcript: &Arc<Mutex<Transcript>>,
    options: &StubOptions,
) -> std::io::Result<()> {
    let (read_half, mut write_half) = socket.into_split();
    let mut reader = BufReader::new(read_half);

    write_half.write_all(b"220 stub.test ESMTP ready\r\n").await?;
    write_half.flush().await?;

    let mut line = String::new();
    loop {
        line.clear();
        let Some(read) = read_line(&mut reader, &mut line).await else {
            return Ok(());
        };
        if read == 0 {
            return Ok(());
        }

        let command = line.trim_end_matches(['\r', '\n']).to_owned();
        let upper = command.to_ascii_uppercase();

        if upper.starts_with("EHLO") {
            record(transcript, command);
            let mut reply = String::from("250-stub.test greets you\r\n");
            if options.advertise_starttls {
                reply.push_str("250-STARTTLS\r\n");
            }
            if options.advertise_auth {
                reply.push_str("250-AUTH PLAIN LOGIN\r\n");
            }
            reply.push_str("250 HELP\r\n");
            write_half.write_all(reply.as_bytes()).await?;
        } else if upper.starts_with("HELO") {
            record(transcript, command);
            write_half.write_all(b"250 stub.test\r\n").await?;
        } else if upper.starts_with("MAIL FROM:") {
            record(transcript, command);
            write_half.write_all(b"250 2.1.0 Ok\r\n").await?;
        } else if upper.starts_with("RCPT TO:") {
            record(transcript, command);
            if options.reject_recipients {
                write_half
                    .write_all(b"550 5.1.1 Mailbox unavailable\r\n")
                    .await?;
            } else {
                write_half.write_all(b"250 2.1.5 Ok\r\n").await?;
            }
        } else if upper == "DATA" {
            record(transcript, command);
            write_half
                .write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                .await?;
            write_half.flush().await?;

            let mut body = String::new();
            loop {
                line.clear();
                let Some(read) = read_line(&mut reader, &mut line).await else {
                    return Ok(());
                };
                if read == 0 {
                    return Ok(());
                }
                if line == ".\r\n" || line == ".\n" {
                    break;
                }
                body.push_str(&line);
            }
            transcript
                .lock()
                .expect("the transcript is not poisoned")
                .messages
                .push(body);
            write_half.write_all(b"250 2.0.0 Ok: queued\r\n").await?;
        } else if upper == "QUIT" {
            record(transcript, command);
            write_half.write_all(b"221 2.0.0 Bye\r\n").await?;
            write_half.flush().await?;
            return Ok(());
        } else if upper.starts_with("AUTH PLAIN") || upper.starts_with("AUTH LOGIN") {
            record(transcript, command);
            write_half
                .write_all(b"235 2.7.0 Authentication successful\r\n")
                .await?;
        } else {
            record(transcript, command);
            write_half.write_all(b"250 2.0.0 Ok\r\n").await?;
        }

        write_half.flush().await?;
    }
}

async fn read_line<R>(reader: &mut R, line: &mut String) -> Option<usize>
where
    R: AsyncBufRead + Unpin,
{
    let read = tokio::time::timeout(Duration::from_secs(10), reader.read_line(line)).await;
    match read {
        Ok(Ok(read)) => Some(read),
        _ => None,
    }
}

fn record(transcript: &Arc<Mutex<Transcript>>, command: String) {
    transcript
        .lock()
        .expect("the transcript is not poisoned")
        .commands
        .push(command);
}
