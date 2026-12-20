//! Loopback-only host for the private, standalone HumanGenProc studio.

mod http;
mod model;

use model::Model;
use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

const WORKERS: usize = 8;
const USAGE: &str = "Usage: human-studio-server [--root DIRECTORY] [--port PORT]\n\
    Defaults to the executable directory and port 8348 on 127.0.0.1.";

fn main() -> io::Result<()> {
    let mut root = None;
    let mut port = 8348;
    let mut args = env::args_os().skip(1);
    let usage = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--root") => root = Some(PathBuf::from(args.next().ok_or_else(usage)?)),
            Some("--port") => {
                port = args
                    .next()
                    .and_then(|s| s.to_str()?.parse().ok())
                    .ok_or_else(usage)?;
            }
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(usage()),
        }
    }
    let root = match root {
        Some(path) => path,
        None => env::current_exe()?.parent().ok_or_else(usage)?.to_owned(),
    };
    serve(&root.canonicalize()?, port)
}

fn serve(root: &Path, port: u16) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let address = listener.local_addr()?;
    // Give each worker an independent file cursor. File::try_clone would share
    // the offset and interleave reads from concurrent model requests.
    let archive = root.join("model.hgp");
    let models = (0..WORKERS)
        .map(|_| {
            let file = File::open(&archive).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("Could not open model.hgp in the studio root: {e}"),
                )
            })?;
            Model::mount(file)
        })
        .collect::<io::Result<Vec<_>>>()?;
    println!("http://{address}/");
    io::stdout().flush()?;
    thread::scope(|scope| {
        for mut model in models {
            let listener = &listener;
            scope.spawn(move || {
                for connection in listener.incoming() {
                    match connection {
                        Ok(mut stream) => {
                            // A tab can cancel a large stream on lock or navigation.
                            if let Err(e) =
                                http::handle(&mut stream, address.port(), root, &mut model)
                                && matches!(
                                    e.kind(),
                                    io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                                )
                            {
                                eprintln!("Invalid studio data: {e}");
                            }
                        }
                        Err(e) => {
                            eprintln!("Could not accept connection: {e}");
                            thread::sleep(Duration::from_millis(200));
                        }
                    }
                }
            });
        }
    });
    Ok(())
}
