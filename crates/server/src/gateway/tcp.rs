//! TCP connections, from devices and to servers that some protocols poll.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use fleet_core::keys;
use socket2::{Domain, Protocol as SocketProtocol, Socket, Type};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::engine::{Engine, Output, Source};
use super::{canonical, tls};

const READ_BUFFER: usize = 8 * 1024;
const BACKLOG: i32 = 1024;
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// Used when a protocol has no `.interval`. Traccar then never connects again.
const RECONNECT_DELAY: Duration = Duration::from_secs(60);

/// Opens a socket on one address, or on all of them with IPv4 and IPv6.
pub(super) fn open_socket(address: Option<IpAddr>, port: u16, datagram: bool) -> Result<Socket> {
    let (kind, protocol) =
        if datagram { (Type::DGRAM, SocketProtocol::UDP) } else { (Type::STREAM, SocketProtocol::TCP) };
    let open = |address: IpAddr| -> std::io::Result<Socket> {
        let address = SocketAddr::new(address, port);
        let socket = Socket::new(Domain::for_address(address), kind, Some(protocol))?;
        if address.ip() == IpAddr::V6(Ipv6Addr::UNSPECIFIED) {
            socket.set_only_v6(false)?;
        }
        if !datagram {
            socket.set_reuse_address(true)?;
        }
        socket.set_nonblocking(true)?;
        socket.bind(&address.into())?;
        Ok(socket)
    };
    let result = match address {
        Some(address) => open(address),
        None => open(Ipv6Addr::UNSPECIFIED.into()).or_else(|error| {
            // A machine without IPv6. A port that is taken stays taken.
            if error.kind() == std::io::ErrorKind::AddrInUse { Err(error) } else { open(Ipv4Addr::UNSPECIFIED.into()) }
        }),
    };
    result.with_context(|| format!("cannot open port {port}"))
}

pub(super) fn bind(address: Option<IpAddr>, port: u16) -> Result<TcpListener> {
    let socket = open_socket(address, port, false)?;
    socket.listen(BACKLOG)?;
    Ok(TcpListener::from_std(socket.into())?)
}

pub(super) async fn serve(
    source: Source,
    listener: TcpListener,
    acceptor: Option<tls::Acceptor>,
    stop: CancellationToken,
    tasks: TaskTracker,
) {
    loop {
        let accepted = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => accepted,
        };
        let (stream, remote) = match accepted {
            Ok((stream, remote)) => (stream, canonical(remote)),
            Err(error) => {
                // Usually too many open files. Trying again at once would keep a processor busy.
                tracing::warn!(protocol = source.protocol.name, %error, "cannot accept a connection");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Some(admission) = source.shared.limits.admit(remote.ip()) else {
            tracing::warn!(protocol = source.protocol.name, %remote, "too many connections");
            continue;
        };
        let (source, acceptor, stop) = (source.clone(), acceptor.clone(), stop.clone());
        tasks.spawn(async move {
            let _admission = admission;
            let protocol = source.protocol.name;
            if let Err(error) = accept(source, stream, remote, acceptor, stop).await {
                tracing::debug!(protocol, %remote, "connection failed: {error:#}");
            }
        });
    }
}

async fn accept(
    source: Source,
    stream: TcpStream,
    remote: SocketAddr,
    acceptor: Option<tls::Acceptor>,
    stop: CancellationToken,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let local = stream.local_addr()?;
    match acceptor {
        Some(acceptor) => {
            let secured = tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream));
            let stream = secured.await.context("the TLS handshake took too long")??;
            run(&source, stream, local, remote, stop).await;
        }
        None => run(&source, stream, local, remote, stop).await,
    }
    Ok(())
}

/// Java `TrackerClient`: connects to a server and does so again when the connection ends.
pub(super) async fn connect(source: Source, host: String, port: u16, secure: bool, stop: CancellationToken) {
    let config = &source.shared.core.config;
    let protocol = source.protocol.name;
    let interval = u64::try_from(config.get_i64(&keys::PROTOCOL_INTERVAL.with_prefix(protocol))).unwrap_or(0);
    let delay = if interval > 0 { Duration::from_secs(interval) } else { RECONNECT_DELAY };
    let limit = Duration::from_millis(config.get_i32(&keys::CLIENT_CONNECT_TIMEOUT).max(1) as u64);
    loop {
        let attempt = tokio::select! {
            () = stop.cancelled() => return,
            attempt = connect_once(&source, &host, port, secure, limit, &stop) => attempt,
        };
        if let Err(error) = attempt {
            tracing::warn!(protocol, "connection failed: {error:#}");
        }
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(delay) => {}
        }
    }
}

async fn connect_once(
    source: &Source,
    host: &str,
    port: u16,
    secure: bool,
    limit: Duration,
    stop: &CancellationToken,
) -> Result<()> {
    let stream = tokio::time::timeout(limit, TcpStream::connect((host, port))).await.context("no answer in time")??;
    let (local, remote) = (stream.local_addr()?, canonical(stream.peer_addr()?));
    if secure {
        let stream = tokio::time::timeout(HANDSHAKE_TIMEOUT, tls::connect(stream, host)).await;
        run(source, stream.context("the TLS handshake took too long")??, local, remote, stop.clone()).await;
    } else {
        run(source, stream, local, remote, stop.clone()).await;
    }
    Ok(())
}

struct Writer<S>(WriteHalf<S>);

impl<S: AsyncWrite + Send> Output for Writer<S> {
    async fn send(&mut self, bytes: &[u8], _remote: Option<SocketAddr>) -> Result<()> {
        let write = async {
            self.0.write_all(bytes).await?;
            self.0.flush().await
        };
        tokio::time::timeout(WRITE_TIMEOUT, write).await.context("the device does not take data")??;
        Ok(())
    }
}

/// Serves one connection until either side ends it.
async fn run<S>(source: &Source, stream: S, local: SocketAddr, remote: SocketAddr, stop: CancellationToken)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut engine = Engine::new(source, local, false);
    let (id, protocol) = (engine.channel.id, source.protocol.name);
    tracing::debug!(id, protocol, %remote, "connected");
    let (mut reader, writer) = tokio::io::split(stream);
    let mut writer = Writer(writer);
    let result = exchange(source, &mut engine, &mut reader, &mut writer, remote, &stop).await;
    match &result {
        Ok(()) => tracing::debug!(id, protocol, %remote, "disconnected"),
        // Devices often drop a connection without closing it.
        Err(error) if error.downcast_ref().is_some_and(is_hang_up) => {
            tracing::debug!(id, protocol, %remote, "disconnected: {error:#}");
        }
        Err(error) => tracing::warn!(id, protocol, %remote, "disconnected: {error:#}"),
    }
    engine.close(remote, stop.is_cancelled()).await;
    let _ = tokio::time::timeout(Duration::from_secs(1), writer.0.shutdown()).await;
}

async fn exchange(
    source: &Source,
    engine: &mut Engine,
    reader: &mut (impl AsyncRead + Unpin + Send),
    output: &mut impl Output,
    remote: SocketAddr,
    stop: &CancellationToken,
) -> Result<()> {
    let config = &source.shared.core.config;
    let own_timeout = config.get_i32(&keys::PROTOCOL_TIMEOUT.with_prefix(source.protocol.name));
    let timeout = if own_timeout == 0 { config.get_i32(&keys::SERVER_TIMEOUT) } else { own_timeout };
    let idle = u64::try_from(timeout).ok().filter(|seconds| *seconds > 0).map(Duration::from_secs);

    let mut polls = engine.poll_interval().map(|seconds| tokio::time::interval(Duration::from_secs(seconds)));
    let mut buffer = vec![0; READ_BUFFER];
    let mut last_read = Instant::now();
    loop {
        let idle_end = async {
            match idle {
                Some(idle) => tokio::time::sleep_until(last_read + idle).await,
                None => std::future::pending().await,
            }
        };
        let next_poll = async {
            match &mut polls {
                Some(interval) => interval.tick().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = stop.cancelled() => return Ok(()),
            () = idle_end => bail!("timed out"),
            _ = next_poll => engine.poll(remote, output).await?,
            Some(command) = engine.commands.recv() => engine.command(command, output).await?,
            read = reader.read(&mut buffer) => {
                let count = match read {
                    Ok(0) => return Ok(()),
                    Ok(count) => count,
                    Err(error) => return Err(error.into()),
                };
                last_read = Instant::now();
                engine.receive(&buffer[..count], remote, output).await?;
            }
        }
        if engine.is_closed() {
            return Ok(());
        }
    }
}

fn is_hang_up(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    matches!(error.kind(), ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof)
}
