use std::{
    io,
    sync::atomic::{AtomicU8, Ordering},
};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{Ack, MAX_MESSAGE_BYTES};

const VERSION: u8 = 1;
const NONCE_BYTES: usize = 32;
pub(crate) type Key = [u8; 32];

struct Exchange<'a> {
    key: &'a Key,
    client: [u8; NONCE_BYTES],
    server: [u8; NONCE_BYTES],
}

impl Exchange<'_> {
    fn tag(&self, role: u8, data: &[u8]) -> blake3::Hash {
        let mut h = blake3::Hasher::new_keyed(self.key);
        h.update(b"Klauvie named pipe\0");
        h.update(&[VERSION, role]);
        h.update(&self.client);
        h.update(&self.server);
        h.update(data);
        h.finalize()
    }
}

pub(crate) fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("random source unavailable"))?;
    Ok(bytes)
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid IPC message")
}

async fn verify(input: &mut (impl AsyncRead + Unpin), expected: blake3::Hash) -> io::Result<()> {
    let mut tag = [0; 32];
    input.read_exact(&mut tag).await?;
    if expected != blake3::Hash::from_bytes(tag) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "IPC authentication failed",
        ));
    }
    Ok(())
}

pub(crate) async fn receive(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &Key,
    handle: impl FnOnce(&[u8]) -> Ack,
) -> io::Result<()> {
    let (exchange, body) = read_authenticated(stream, key).await?;
    let code = match handle(&body) {
        Ack::Accepted => 1,
        Ack::Duplicate => 2,
        Ack::Rejected => 3,
        Ack::Busy => 4,
        Ack::Healthy => 5,
    };
    stream.write_u8(code).await?;
    stream
        .write_all(exchange.tag(b'A', &[code]).as_bytes())
        .await?;
    if stream.read_u8().await? != VERSION {
        return Err(invalid());
    }
    Ok(())
}

async fn read_authenticated<'a>(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &'a Key,
) -> io::Result<(Exchange<'a>, Vec<u8>)> {
    if stream.read_u8().await? != VERSION {
        return Err(invalid());
    }
    let mut client = [0; NONCE_BYTES];
    stream.read_exact(&mut client).await?;
    let exchange = Exchange {
        key,
        client,
        server: random()?,
    };
    stream.write_all(&exchange.server).await?;
    stream.write_all(exchange.tag(b'S', b"").as_bytes()).await?;
    verify(stream, exchange.tag(b'C', b"")).await?;

    let size = stream.read_u32().await? as usize;
    if size == 0 || size > MAX_MESSAGE_BYTES {
        return Err(invalid());
    }
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await?;
    verify(stream, exchange.tag(b'B', &body)).await?;
    Ok((exchange, body))
}

#[cfg(test)]
pub(crate) async fn consume_without_ack(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &Key,
) -> io::Result<Vec<u8>> {
    read_authenticated(stream, key).await.map(|(_, body)| body)
}

pub(crate) async fn send(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    key: &Key,
    message: &[u8],
    delivery_phase: &AtomicU8,
) -> io::Result<Ack> {
    if message.is_empty() || message.len() > MAX_MESSAGE_BYTES {
        return Err(invalid());
    }
    let mut exchange = Exchange {
        key,
        client: random()?,
        server: [0; NONCE_BYTES],
    };
    stream.write_u8(VERSION).await?;
    stream.write_all(&exchange.client).await?;
    stream.read_exact(&mut exchange.server).await?;
    verify(stream, exchange.tag(b'S', b"")).await?;
    stream.write_all(exchange.tag(b'C', b"").as_bytes()).await?;

    if delivery_phase
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(io::ErrorKind::TimedOut.into());
    }
    stream.write_u32(message.len() as u32).await?;
    stream.write_all(message).await?;
    stream
        .write_all(exchange.tag(b'B', message).as_bytes())
        .await?;
    let code = stream.read_u8().await?;
    verify(stream, exchange.tag(b'A', &[code])).await?;
    let ack = match code {
        1 => Ok(Ack::Accepted),
        2 => Ok(Ack::Duplicate),
        3 => Ok(Ack::Rejected),
        4 => Ok(Ack::Busy),
        5 => Ok(Ack::Healthy),
        _ => Err(invalid()),
    }?;
    // Let the pipe server close without a blocking flush.
    let _ = stream.write_u8(VERSION).await;
    Ok(ack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_frame_is_rejected_after_authentication() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut client, mut server) = tokio::io::duplex(128);
            let key = [22; 32];
            let task = tokio::spawn(async move {
                receive(&mut server, &key, |_| {
                    panic!("oversized payload reached receiver")
                })
                .await
            });
            let mut exchange = Exchange {
                key: &key,
                client: [11; 32],
                server: [0; 32],
            };
            client.write_u8(VERSION).await.unwrap();
            client.write_all(&exchange.client).await.unwrap();
            client.read_exact(&mut exchange.server).await.unwrap();
            verify(&mut client, exchange.tag(b'S', b"")).await.unwrap();
            client
                .write_all(exchange.tag(b'C', b"").as_bytes())
                .await
                .unwrap();
            client
                .write_u32(MAX_MESSAGE_BYTES as u32 + 1)
                .await
                .unwrap();
            assert_eq!(
                task.await.unwrap().unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        });
    }
}
