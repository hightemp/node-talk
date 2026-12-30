//! LAN peer discovery over UDP (T-506, PRD §5.1): periodic `announce`
//! datagrams to the broadcast address of every IPv4 interface and to the
//! multicast group, `bye` on shutdown, own datagrams filtered out.

mod presence;

pub use presence::Presence;

use crate::clock::{Clock, SystemClock};
use crate::proto::v1::{Announce, Datagram};
use socket2::{Domain, Protocol, SockRef, Socket, Type};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

/// Where announces are sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Targets {
    /// Broadcast on every interface + multicast group (production).
    Lan {
        broadcast_port: u16,
        multicast: (Ipv4Addr, u16),
    },
    /// Fixed unicast destinations (tests, manual setups).
    Explicit(Vec<SocketAddr>),
}

#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    /// Port of the main socket (broadcast receive + send); `0` = ephemeral.
    pub listen_port: u16,
    /// Multicast group and port to join for receiving, if any.
    pub multicast: Option<(Ipv4Addr, u16)>,
    pub targets: Targets,
    pub interval: Duration,
}

impl DiscoveryConfig {
    /// Production defaults (FR-D1/FR-D2).
    pub fn lan(broadcast_port: u16, group: Ipv4Addr, multicast_port: u16) -> Self {
        Self {
            listen_port: broadcast_port,
            multicast: Some((group, multicast_port)),
            targets: Targets::Lan {
                broadcast_port,
                multicast: (group, multicast_port),
            },
            interval: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryEvent {
    Announced {
        announce: Announce,
        from: IpAddr,
    },
    Bye {
        peer_id: String,
        from: IpAddr,
    },
    /// Another NodeTalk announces our identity (T-1005): a copied data
    /// folder, or 0.1.x running next to 1.0 with the imported identity.
    Conflict {
        from: IpAddr,
        tcp_port: u16,
    },
}

#[derive(Debug)]
enum Cmd {
    AnnounceNow,
}

/// Handle to the running discovery task.
#[derive(Debug, Clone)]
pub struct Discovery {
    local_port: u16,
    cmd: mpsc::UnboundedSender<Cmd>,
    targets: Arc<Mutex<Targets>>,
    done: CancellationToken,
}

fn bind_udp(port: u16) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(target_os = "solaris"), not(target_os = "illumos")))]
    socket.set_reuse_port(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port).into())?;
    UdpSocket::from_std(socket.into())
}

/// Non-loopback IPv4 interfaces with their broadcast addresses.
/// An address of this machine (loopback or one of its interfaces).
fn is_local(ip: IpAddr) -> bool {
    ip.is_loopback()
        || if_addrs::get_if_addrs()
            .unwrap_or_default()
            .iter()
            .any(|i| i.ip() == ip)
}

/// Own non-loopback IPv4 addresses with their interface names.
pub(crate) fn named_addresses() -> Vec<(String, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some((i.name, v4.ip)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect()
}

/// An interface of a virtual machine or container host, by its name
/// (T-1609): peers on the LAN cannot reach these addresses.
pub fn is_virtual_interface(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "docker", "br-", "virbr", "veth", "vmnet", "vboxnet", "lxcbr", "lxdbr", "podman",
        "cni", "flannel", "cali", "vnet", "kube",
    ];
    const PARTS: &[&str] = &["virtualbox", "vmware", "hyper-v", "(wsl", "vethernet"];
    PREFIXES.iter().any(|p| n.starts_with(p)) || PARTS.iter().any(|p| n.contains(p))
}

pub(crate) fn lan_interfaces() -> Vec<(Ipv4Addr, Option<Ipv4Addr>)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some((v4.ip, v4.broadcast)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect()
}

impl Discovery {
    /// Binds the sockets and spawns the discovery task. It stops (after
    /// sending `bye`) when `cancel` fires.
    pub async fn start(
        config: DiscoveryConfig,
        announce: watch::Receiver<Announce>,
        events: mpsc::Sender<DiscoveryEvent>,
        cancel: CancellationToken,
    ) -> std::io::Result<Self> {
        let main = bind_udp(config.listen_port)?;
        let local_port = main.local_addr()?.port();
        let multicast = match config.multicast {
            Some((group, port)) => {
                let sock = if port == local_port {
                    None
                } else {
                    Some(bind_udp(port)?)
                };
                let target = sock.as_ref().unwrap_or(&main);
                target.set_multicast_loop_v4(true)?;
                let mut joined = false;
                for (iface, _) in lan_interfaces() {
                    joined |= target.join_multicast_v4(group, iface).is_ok();
                }
                if !joined {
                    // No usable interface yet; let the OS pick one.
                    let _ = target.join_multicast_v4(group, Ipv4Addr::UNSPECIFIED);
                }
                sock
            }
            None => None,
        };
        let (cmd, cmd_rx) = mpsc::unbounded_channel();
        let targets = Arc::new(Mutex::new(config.targets.clone()));
        let done = CancellationToken::new();
        let task = Task {
            main,
            multicast,
            announce,
            events,
            targets: targets.clone(),
            clock: Arc::new(SystemClock),
        };
        tokio::spawn(task.run(config.interval, cmd_rx, cancel, done.clone()));
        Ok(Self {
            local_port,
            cmd,
            targets,
            done,
        })
    }

    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    /// Sends an announce right away (startup, nickname change).
    pub fn announce_now(&self) {
        let _ = self.cmd.send(Cmd::AnnounceNow);
    }

    /// Replaces the destinations with fixed unicast addresses.
    pub fn set_targets(&self, targets: Vec<SocketAddr>) {
        *self.targets.lock().expect("targets lock") = Targets::Explicit(targets);
    }

    /// Resolves once the task has sent `bye` and exited.
    pub async fn stopped(&self) {
        self.done.cancelled().await;
    }
}

struct Task {
    main: UdpSocket,
    multicast: Option<UdpSocket>,
    announce: watch::Receiver<Announce>,
    events: mpsc::Sender<DiscoveryEvent>,
    targets: Arc<Mutex<Targets>>,
    clock: Arc<dyn Clock>,
}

impl Task {
    async fn run(
        mut self,
        interval: Duration,
        mut cmd_rx: mpsc::UnboundedReceiver<Cmd>,
        cancel: CancellationToken,
        done: CancellationToken,
    ) {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut buf = vec![0u8; 65_536];
        let mut mbuf = vec![0u8; 65_536];
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = ticker.tick() => self.send_announce().await,
                Some(Cmd::AnnounceNow) = cmd_rx.recv() => self.send_announce().await,
                r = self.main.recv_from(&mut buf) => {
                    if let Ok((n, from)) = r { self.handle(&buf[..n], from).await; }
                }
                r = recv_opt(self.multicast.as_ref(), &mut mbuf) => {
                    if let Ok((n, from)) = r { self.handle(&mbuf[..n], from).await; }
                }
            }
        }
        let bye = Datagram::Bye {
            peer_id: self.announce.borrow().peer_id.clone(),
        };
        self.send(&bye.to_bytes()).await;
        done.cancel();
    }

    async fn send_announce(&mut self) {
        let mut ann = self.announce.borrow_and_update().clone();
        ann.ts = self.clock.now_secs();
        self.send(&Datagram::Announce(ann).to_bytes()).await;
    }

    async fn send(&self, bytes: &[u8]) {
        let targets = self.targets.lock().expect("targets lock").clone();
        match targets {
            Targets::Explicit(addrs) => {
                for addr in addrs {
                    let _ = self.main.send_to(bytes, addr).await;
                }
            }
            Targets::Lan {
                broadcast_port,
                multicast: (group, mport),
            } => {
                let ifaces = lan_interfaces();
                let _ = self
                    .main
                    .send_to(bytes, (Ipv4Addr::BROADCAST, broadcast_port))
                    .await;
                for (_, bcast) in &ifaces {
                    if let Some(b) = bcast {
                        let _ = self.main.send_to(bytes, (*b, broadcast_port)).await;
                    }
                }
                let sock = SockRef::from(&self.main);
                for (ip, _) in &ifaces {
                    if sock.set_multicast_if_v4(ip).is_ok() {
                        let _ = self.main.send_to(bytes, (group, mport)).await;
                    }
                }
                if ifaces.is_empty() {
                    let _ = self.main.send_to(bytes, (group, mport)).await;
                }
            }
        }
    }

    async fn handle(&self, bytes: &[u8], from: SocketAddr) {
        let Ok(datagram) = Datagram::parse(bytes) else {
            tracing::trace!(%from, "ignored malformed discovery datagram");
            return;
        };
        let event = {
            let own = self.announce.borrow();
            match datagram {
                Datagram::Announce(a)
                    if a.peer_id == own.peer_id || a.fingerprint == own.fingerprint =>
                {
                    // Ours come back with our port and key from a local
                    // address; anything else is a second copy of us.
                    let ours = a.tcp_port == own.tcp_port && a.pk == own.pk && is_local(from.ip());
                    if ours {
                        return;
                    }
                    DiscoveryEvent::Conflict {
                        from: from.ip(),
                        tcp_port: a.tcp_port,
                    }
                }
                Datagram::Bye { peer_id } if peer_id == own.peer_id => return,
                Datagram::Announce(announce) => DiscoveryEvent::Announced {
                    announce,
                    from: from.ip(),
                },
                Datagram::Bye { peer_id } => DiscoveryEvent::Bye {
                    peer_id,
                    from: from.ip(),
                },
            }
        };
        let _ = self.events.send(event).await;
    }
}

async fn recv_opt(
    sock: Option<&UdpSocket>,
    buf: &mut [u8],
) -> std::io::Result<(usize, SocketAddr)> {
    match sock {
        Some(s) => s.recv_from(buf).await,
        None => std::future::pending().await,
    }
}
