use std::{
    io,
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcHealth {
    Ready,
    Disconnected,
    Retrying {
        attempt: u8,
        delay: Duration,
        cause: io::ErrorKind,
    },
    Unavailable {
        cause: io::ErrorKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RuntimeTransport {
    #[cfg(windows)]
    Native,
    #[cfg(all(windows, feature = "panel-validation"))]
    PanelValidation(klauvie_ipc::PanelScope),
    /// Portable storage host. Does not claim monitoring readiness.
    Disabled,
}

pub(super) struct Transport {
    health: Arc<Mutex<IpcHealth>>,
    worker: Option<JoinHandle<()>>,
    #[cfg(windows)]
    stop: Option<tokio::sync::watch::Sender<bool>>,
}

impl Transport {
    pub fn start(
        mode: RuntimeTransport,
        receiver: Arc<crate::PersistentEventReceiver>,
        lease: Arc<klauvie_storage::RuntimeLease>,
    ) -> Self {
        #[cfg(windows)]
        if mode != RuntimeTransport::Disabled {
            let mut transport = Self::unavailable(io::ErrorKind::NotConnected);
            set(&transport.health, IpcHealth::Disconnected);
            let health = Arc::clone(&transport.health);
            let (stop, cancelled) = tokio::sync::watch::channel(false);
            let worker = std::thread::Builder::new()
                .name("klauvie-ipc".into())
                .spawn(move || {
                    let result = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build();
                    match result {
                        Ok(runtime) => runtime.block_on(serve(&receiver, &health, cancelled, mode)),
                        Err(error) => set(
                            &health,
                            IpcHealth::Unavailable {
                                cause: error.kind(),
                            },
                        ),
                    }
                    drop(receiver);
                    drop(lease);
                });
            match worker {
                Ok(worker) => {
                    transport.worker = Some(worker);
                    transport.stop = Some(stop);
                }
                Err(error) => set(
                    &transport.health,
                    IpcHealth::Unavailable {
                        cause: error.kind(),
                    },
                ),
            }
            return transport;
        }
        let _ = (mode, receiver, lease);
        Self::unavailable(io::ErrorKind::Unsupported)
    }

    fn unavailable(cause: io::ErrorKind) -> Self {
        Self {
            health: Arc::new(Mutex::new(IpcHealth::Unavailable { cause })),
            worker: None,
            #[cfg(windows)]
            stop: None,
        }
    }

    pub fn health(&self) -> IpcHealth {
        *self
            .health
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub fn close(&mut self) {
        #[cfg(windows)]
        if let Some(stop) = self.stop.take() {
            stop.send_replace(true);
            set(&self.health, IpcHealth::Disconnected);
        }
    }

    pub fn poll_closed(&mut self) -> io::Result<bool> {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return Ok(false);
        }
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| io::Error::other("IPC worker stopped unexpectedly"))?;
        }
        Ok(true)
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(windows)]
fn set(health: &Mutex<IpcHealth>, value: IpcHealth) {
    *health.lock().unwrap_or_else(|error| error.into_inner()) = value;
}

#[cfg(any(windows, test))]
fn retry_delay(attempt: u8, cause: io::ErrorKind) -> Option<Duration> {
    match cause {
        io::ErrorKind::WouldBlock
        | io::ErrorKind::AddrInUse
        | io::ErrorKind::Interrupted
        | io::ErrorKind::TimedOut
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::NotConnected
        | io::ErrorKind::Other
            if attempt <= 5 =>
        {
            Some(Duration::from_millis(
                25 * (1 << (attempt.saturating_sub(1))),
            ))
        }
        _ => None,
    }
}

#[cfg(windows)]
async fn serve(
    receiver: &crate::PersistentEventReceiver,
    health: &Mutex<IpcHealth>,
    mut cancelled: tokio::sync::watch::Receiver<bool>,
    mode: RuntimeTransport,
) {
    let mut attempt = 0u8;
    loop {
        if *cancelled.borrow() {
            break;
        }
        let endpoint = match &mode {
            RuntimeTransport::Native => klauvie_ipc::Endpoint::bind(),
            #[cfg(feature = "panel-validation")]
            RuntimeTransport::PanelValidation(scope) => {
                klauvie_ipc::Endpoint::bind_panel_validation(scope)
            }
            RuntimeTransport::Disabled => return,
        };
        let error = match endpoint {
            Ok(mut endpoint) => {
                set(health, IpcHealth::Ready);
                loop {
                    tokio::select! {
                        biased;
                        _ = cancelled.changed() => return,
                        result = receiver.serve_once(&mut endpoint) => match result {
                            Ok(()) => attempt = 0,
                            Err(error) => break error,
                        }
                    }
                }
            }
            Err(error) => error,
        };
        attempt += 1;
        let cause = error.kind();
        let Some(delay) = retry_delay(attempt, cause) else {
            set(health, IpcHealth::Unavailable { cause });
            break;
        };
        set(
            health,
            IpcHealth::Retrying {
                attempt,
                delay,
                cause,
            },
        );
        tokio::select! {
            biased;
            _ = cancelled.changed() => break,
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_backoff_is_exponential_and_bounded() {
        let delays: Vec<_> = (1..=6)
            .map(|attempt| {
                retry_delay(attempt, io::ErrorKind::BrokenPipe).map(|delay| delay.as_millis())
            })
            .collect();
        assert_eq!(
            delays,
            [Some(25), Some(50), Some(100), Some(200), Some(400), None]
        );
        assert_eq!(retry_delay(1, io::ErrorKind::PermissionDenied), None);
    }
}
