use std::{collections::HashMap, io, num::NonZeroU8, sync::mpsc, thread, time::Instant};

use interprocess::os::windows::{
    named_pipe::{
        PipeListenerOptions,
        pipe_mode::Bytes,
        tokio::{PipeListener, PipeStream},
    },
    security_descriptor::SecurityDescriptor,
};
use keyring_core::{Entry, api::CredentialStoreApi};
use nt_token::OwnedToken;
use tokio::{net::windows::named_pipe::ClientOptions, runtime::Builder, time::timeout};
use widestring::U16CString;
use windows::Win32::Security::TOKEN_QUERY;
use windows_native_keyring_store::Store;
use zeroize::{Zeroize, Zeroizing};

use crate::{Ack, CONNECTION_BUDGET, Delivery, IPC_BUDGET, MAX_MESSAGE_BYTES, protocol};

type Listener = PipeListener<Bytes, Bytes>;
struct Connection(Option<PipeStream<Bytes, Bytes>>);

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(stream) = self.0.take() {
            // Interprocess otherwise starts a detached flush on drop.
            stream.evade_limbo();
        }
    }
}
/// The IPC namespace: the lease pipe and credential names end with it. Automated tests get their
/// own, so a test never takes the running app's place, never receives the owner's real hook
/// events and never deletes the app's credential. It is fixed at compile time: there is no
/// runtime switch, and a release build cannot carry the test namespace.
#[cfg(any(test, feature = "isolated-tests"))]
const SCOPE: &str = ".test";
#[cfg(not(any(test, feature = "isolated-tests")))]
const SCOPE: &str = "";

#[cfg(all(feature = "isolated-tests", not(debug_assertions)))]
compile_error!("the `isolated-tests` IPC namespace is for debug test builds only");

const KEY_BYTES: usize = 32;
const ADDRESS_BYTES: usize = 16;
const CREDENTIAL_BYTES: usize = ADDRESS_BYTES + KEY_BYTES;

pub struct Endpoint {
    address: [u8; ADDRESS_BYTES],
    key: Zeroizing<protocol::Key>,
    listener: Listener,
    credential: Entry,
    _lease: Listener,
}

/// A separate capability name for a disposable manual panel test.
#[cfg(feature = "panel-validation")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelScope(String);

#[cfg(feature = "panel-validation")]
impl PanelScope {
    pub fn new(id: &str) -> io::Result<Self> {
        if id.len() != 32
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self(format!(".validation.{id}")))
    }

    pub fn forward(self, message: &[u8]) -> Delivery {
        forward_scoped(message, self.0)
    }
}

impl Endpoint {
    /// Called inside a Tokio I/O runtime.
    pub fn bind() -> io::Result<Self> {
        Self::bind_scoped(SCOPE)
    }

    #[cfg(feature = "panel-validation")]
    pub fn bind_panel_validation(scope: &PanelScope) -> io::Result<Self> {
        Self::bind_scoped(&scope.0)
    }

    fn bind_scoped(scope: &str) -> io::Result<Self> {
        let sid = logon_sid()?;
        let lease = listen(&format!(r"\\.\pipe\Klauvie.lease.{sid}{scope}"), &sid)?;
        let address = protocol::random()?;
        let key = Zeroizing::new(protocol::random()?);
        let listener = listen(&pipe_name(&address), &sid)?;
        let credential = credential(&sid, scope)?;
        let mut secret = Zeroizing::new([0; CREDENTIAL_BYTES]);
        secret[..ADDRESS_BYTES].copy_from_slice(&address);
        secret[ADDRESS_BYTES..].copy_from_slice(&*key);
        credential.set_secret(&*secret).map_err(credential_error)?;
        Ok(Self {
            address,
            key,
            listener,
            credential,
            _lease: lease,
        })
    }

    /// Processes one connection. The callback acknowledges application processing.
    pub async fn receive(&mut self, handle: impl FnOnce(&[u8]) -> Ack) -> io::Result<()> {
        self.receive_async(|body| std::future::ready(handle(&body)))
            .await
    }

    /// Accepts a bounded async response while the writer commits off the I/O runtime.
    pub async fn receive_async<F: std::future::Future<Output = Ack>>(
        &mut self,
        handle: impl FnOnce(Vec<u8>) -> F,
    ) -> io::Result<()> {
        self.receive_connection(handle).await?
    }

    /// Outer errors indicate listener failure. Inner errors concern one client only.
    pub async fn receive_connection<F: std::future::Future<Output = Ack>>(
        &mut self,
        handle: impl FnOnce(Vec<u8>) -> F,
    ) -> io::Result<io::Result<()>> {
        receive_connection(&self.listener, &self.key, handle).await
    }
}

async fn receive_connection<F: std::future::Future<Output = Ack>>(
    listener: &Listener,
    key: &protocol::Key,
    handle: impl FnOnce(Vec<u8>) -> F,
) -> io::Result<io::Result<()>> {
    let mut connection = Connection(Some(listener.accept().await?));
    let stream = connection.0.as_mut().ok_or(io::ErrorKind::NotConnected)?;
    Ok(timeout(IPC_BUDGET, protocol::receive(stream, key, handle))
        .await
        .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into())))
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if let Ok(mut secret) = self.credential.get_secret() {
            if secret.get(..ADDRESS_BYTES) == Some(self.address.as_slice()) {
                let _ = self.credential.delete_credential();
            }
            secret.zeroize();
        }
    }
}

fn logon_sid() -> io::Result<String> {
    let token = OwnedToken::from_current_process(TOKEN_QUERY)
        .map_err(|_| io::ErrorKind::PermissionDenied)?;
    let groups = token
        .logon_sid()
        .map_err(|_| io::ErrorKind::PermissionDenied)?;
    let [group] = groups.as_slice() else {
        return Err(io::ErrorKind::PermissionDenied.into());
    };
    let sid = group
        .sid()
        .to_string()
        .map_err(|_| io::ErrorKind::PermissionDenied)?;
    if !sid.starts_with("S-1-5-5-")
        || !sid
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b'S')
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(sid)
}

fn listen(path: &str, sid: &str) -> io::Result<Listener> {
    let sddl = U16CString::from_str(format!("D:P(A;;GA;;;{sid})")).map_err(io::Error::other)?;
    let acl = SecurityDescriptor::deserialize(&sddl)?;
    PipeListenerOptions::new()
        .path(U16CString::from_str(path).map_err(io::Error::other)?)
        .accept_remote(false)
        .instance_limit(NonZeroU8::new(8))
        .security_descriptor(Some(acl))
        .create_tokio_duplex::<Bytes>()
}

fn credential(sid: &str, scope: &str) -> io::Result<Entry> {
    let target = format!("Klauvie.IPC.v1.{sid}{scope}");
    let modifiers = HashMap::from([("target", target.as_str()), ("persistence", "Session")]);
    Store::new()
        .and_then(|store| store.build("Klauvie.IPC", sid, Some(&modifiers)))
        .map_err(credential_error)
}

fn credential_error(_: keyring_core::Error) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "IPC credential is unavailable",
    )
}

fn pipe_name(address: &[u8; ADDRESS_BYTES]) -> String {
    use std::fmt::Write;
    let mut name = String::from(r"\\.\pipe\Klauvie.v1.");
    for byte in address {
        let _ = write!(name, "{byte:02x}");
    }
    name
}

/// Intended for the short-lived hook process. One worker covers synchronous OS calls;
/// the process exits on deadline even if Windows has not returned from such a call.
pub fn forward(message: &[u8]) -> Delivery {
    forward_scoped(message, SCOPE.to_owned())
}

fn forward_scoped(message: &[u8], scope: String) -> Delivery {
    use std::sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    };

    if message.is_empty() || message.len() > MAX_MESSAGE_BYTES {
        return Delivery::Acknowledged(Ack::Rejected);
    }
    let start = Instant::now();
    let (tx, rx) = mpsc::sync_channel(1);
    let body = message.to_vec();
    let attempted = Arc::new(AtomicU8::new(0));
    let worker_attempted = attempted.clone();
    if thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(forward_worker(&body, start, &worker_attempted, &scope));
        })
        .is_err()
    {
        return Delivery::Unavailable;
    }
    match rx.recv_timeout(IPC_BUDGET.saturating_sub(start.elapsed())) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            if attempted.swap(2, Ordering::AcqRel) == 1 {
                Delivery::UnknownDelivery
            } else {
                Delivery::Timeout
            }
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Delivery::UnknownDelivery,
    }
}

fn forward_worker(
    message: &[u8],
    start: Instant,
    attempted: &std::sync::atomic::AtomicU8,
    scope: &str,
) -> Delivery {
    let Ok(secret) = logon_sid()
        .and_then(|sid| credential(&sid, scope))
        .and_then(|entry| {
            entry
                .get_secret()
                .map(Zeroizing::new)
                .map_err(credential_error)
        })
    else {
        return Delivery::Unavailable;
    };
    if secret.len() != CREDENTIAL_BYTES {
        return Delivery::Unavailable;
    }
    let Ok(address) = secret[..ADDRESS_BYTES].try_into() else {
        return Delivery::Unavailable;
    };
    let Ok(key) = (&secret[ADDRESS_BYTES..]).try_into() else {
        return Delivery::Unavailable;
    };
    let Ok(runtime) = Builder::new_current_thread().enable_all().build() else {
        return Delivery::Unavailable;
    };
    if start.elapsed() >= CONNECTION_BUDGET {
        return Delivery::Timeout;
    }
    runtime.block_on(async {
        let mut options = ClientOptions::new();
        // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION.
        options.security_qos_flags(0x0011_0000);
        let name = pipe_name(address);
        let mut stream = loop {
            match options.open(&name) {
                Ok(stream) => break stream,
                Err(error) if error.raw_os_error() == Some(231) => {
                    let remaining = CONNECTION_BUDGET.saturating_sub(start.elapsed());
                    if remaining.is_zero() {
                        return Delivery::Busy;
                    }
                    tokio::time::sleep(remaining.min(std::time::Duration::from_millis(5))).await;
                }
                Err(_) => return Delivery::Unavailable,
            }
        };
        if start.elapsed() >= CONNECTION_BUDGET {
            return Delivery::Timeout;
        }
        match timeout(
            IPC_BUDGET.saturating_sub(start.elapsed()),
            protocol::send(&mut stream, key, message, attempted),
        )
        .await
        {
            Ok(Ok(ack)) => Delivery::Acknowledged(ack),
            _ if attempted.load(std::sync::atomic::Ordering::Acquire) == 1 => {
                Delivery::UnknownDelivery
            }
            Err(_) => Delivery::Timeout,
            Ok(Err(_)) => Delivery::Unavailable,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU8;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn isolated_pipe_keeps_listener_available_after_client_error() {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let key = Zeroizing::new(protocol::random().unwrap());
            let name = pipe_name(&protocol::random().unwrap());
            let listener = listen(&name, &logon_sid().unwrap()).unwrap();
            let mut bad = ClientOptions::new().open(&name).unwrap();
            bad.write_u8(255).await.unwrap();
            let result =
                receive_connection(&listener, &key, |_| std::future::ready(Ack::Busy)).await;
            assert!(
                result.unwrap().is_err(),
                "client error must not require listener retry"
            );
            drop(bad);

            let mut client = ClientOptions::new().open(&name).unwrap();
            let client_key = Zeroizing::new(*key);
            let sent = tokio::spawn(async move {
                protocol::send(&mut client, &client_key, b"fixture", &AtomicU8::new(0)).await
            });
            receive_connection(&listener, &key, |body| {
                assert_eq!(body, b"fixture");
                std::future::ready(Ack::Durable)
            })
            .await
            .unwrap()
            .unwrap();
            assert_eq!(sent.await.unwrap().unwrap(), Ack::Durable);
        });
    }

    #[test]
    fn windows_pipe_authentication_limits_and_delivery() {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let mut endpoint = Endpoint::bind().unwrap();
            assert!(
                Endpoint::bind().is_err(),
                "first instance must reject a collision"
            );
            let entry = credential(&logon_sid().unwrap(), SCOPE).unwrap();
            let stored = Zeroizing::new(entry.get_secret().unwrap());
            assert_eq!(stored.len(), CREDENTIAL_BYTES);
            assert!(stored[..ADDRESS_BYTES] == endpoint.address);
            let name = pipe_name(&endpoint.address);

            let mut wrong = ClientOptions::new().open(&name).unwrap();
            let bad = tokio::spawn(async move {
                protocol::send(&mut wrong, &[7; 32], b"fixture", &AtomicU8::new(0)).await
            });
            assert!(
                endpoint
                    .receive(|_| panic!("unauthorized payload"))
                    .await
                    .is_err()
            );
            assert!(bad.await.unwrap().is_err());

            let mut unsupported = ClientOptions::new().open(&name).unwrap();
            unsupported.write_u8(255).await.unwrap();
            assert!(endpoint.receive(|_| panic!("wrong version")).await.is_err());
            drop(unsupported);

            let idle = ClientOptions::new().open(&name).unwrap();
            let before = Instant::now();
            assert_eq!(
                endpoint
                    .receive(|_| panic!("anonymous payload"))
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
            assert!(before.elapsed() >= IPC_BUDGET);
            assert!(before.elapsed().as_secs() < 2);
            drop(idle);

            for ack in [Ack::Accepted, Ack::Duplicate, Ack::Rejected, Ack::Busy] {
                let before = Instant::now();
                let client = tokio::task::spawn_blocking(|| forward(b"fixture"));
                timeout(
                    IPC_BUDGET,
                    endpoint.receive(|bytes| {
                        assert_eq!(bytes, b"fixture");
                        ack
                    }),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(client.await.unwrap(), Delivery::Acknowledged(ack));
                eprintln!("IPC round trip: {:?}", before.elapsed());
            }
            let client = tokio::task::spawn_blocking(|| forward(b"missing ack fixture"));
            let mut stream = timeout(IPC_BUDGET, endpoint.listener.accept())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                timeout(
                    IPC_BUDGET,
                    protocol::consume_without_ack(&mut stream, &endpoint.key)
                )
                .await
                .unwrap()
                .unwrap(),
                b"missing ack fixture"
            );
            stream.evade_limbo();
            assert_eq!(client.await.unwrap(), Delivery::UnknownDelivery);

            let old_address = endpoint.address;
            let old_key = Zeroizing::new(*endpoint.key);
            drop(endpoint);
            assert!(entry.get_secret().is_err());
            let before = Instant::now();
            assert_eq!(forward(b"fixture"), Delivery::Unavailable);
            eprintln!("Offline exit: {:?}", before.elapsed());
            assert_eq!(
                forward(&[0; MAX_MESSAGE_BYTES + 1]),
                Delivery::Acknowledged(Ack::Rejected)
            );
            let mut new = Endpoint::bind().unwrap();
            assert_ne!(new.address, old_address);
            assert!(ClientOptions::new().open(pipe_name(&old_address)).is_err());
            let mut old_client = ClientOptions::new().open(pipe_name(&new.address)).unwrap();
            let stale = tokio::spawn(async move {
                protocol::send(&mut old_client, &old_key, b"old key", &AtomicU8::new(0)).await
            });
            assert!(
                new.receive(|_| panic!("old key reached receiver"))
                    .await
                    .is_err()
            );
            assert!(stale.await.unwrap().is_err());

            let restricted_name = pipe_name(&protocol::random::<ADDRESS_BYTES>().unwrap());
            let _restricted = listen(&restricted_name, "S-1-5-18").unwrap();
            assert_eq!(
                ClientOptions::new()
                    .open(&restricted_name)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::PermissionDenied
            );
        });
    }
}
