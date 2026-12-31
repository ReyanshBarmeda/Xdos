//! Full-duplex byte channels between processes.
//!
//! A channel has two endpoints (A and B). Each direction has its own
//! bounded queue of `CHANNEL_CAPACITY` bytes. An endpoint stays usable as
//! long as at least one handle in some process refers to it:
//!
//! * When every handle for one side is closed, the peer's `recv` drains
//!   whatever is already queued and then reports EOF (`0` bytes), while
//!   the peer's `send` fails with `-EPIPE`.
//! * When both sides have no handles left the channel is removed from the
//!   table entirely.
//!
//! Operations here never block: the syscall layer retries them and calls
//! `scheduler::block_current()` when they return `WouldBlock`, so no
//! scheduler lock is ever held while these mutexes are taken.

use crate::sync::Mutex;
use crate::task::WaitReason;
use alloc::collections::{BTreeMap, VecDeque};
use core::sync::atomic::{AtomicU64, Ordering};
use zeybros_abi::syscall::CHANNEL_CAPACITY;

/// Identifies one endpoint of a channel. Copied freely as a plain value;
/// references are accounted for by `Handle::dup` / `Handle::release`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelEndpoint {
    pub id: u64,
    /// 0 = endpoint A, 1 = endpoint B.
    pub side: u8,
}

impl ChannelEndpoint {
    fn peer_side(self) -> u8 {
        1 - self.side
    }
}

struct Channel {
    /// Bytes written by side A waiting to be read by side B.
    a_to_b: VecDeque<u8>,
    /// Bytes written by side B waiting to be read by side A.
    b_to_a: VecDeque<u8>,
    a_refs: u32,
    b_refs: u32,
}

impl Channel {
    fn send_queue_mut(&mut self, side: u8) -> &mut VecDeque<u8> {
        if side == 0 {
            &mut self.a_to_b
        } else {
            &mut self.b_to_a
        }
    }

    fn recv_queue_mut(&mut self, at_side: u8) -> &mut VecDeque<u8> {
        if at_side == 0 {
            &mut self.b_to_a
        } else {
            &mut self.a_to_b
        }
    }

    fn refs(&self, side: u8) -> u32 {
        if side == 0 {
            self.a_refs
        } else {
            self.b_refs
        }
    }

    fn refs_mut(&mut self, side: u8) -> &mut u32 {
        if side == 0 {
            &mut self.a_refs
        } else {
            &mut self.b_refs
        }
    }
}

static CHANNELS: Mutex<BTreeMap<u64, Channel>> = Mutex::new(BTreeMap::new());
static NEXT_CHANNEL_ID: AtomicU64 = AtomicU64::new(1);

pub enum SendOutcome {
    Wrote(usize),
    WouldBlock,
    Closed,
}

pub enum RecvOutcome {
    Read(usize),
    WouldBlock,
    Eof,
}

/// Create a new channel with one reference held for each endpoint.
pub fn create() -> (ChannelEndpoint, ChannelEndpoint) {
    let id = NEXT_CHANNEL_ID.fetch_add(1, Ordering::Relaxed);
    CHANNELS.lock().insert(
        id,
        Channel {
            a_to_b: VecDeque::new(),
            b_to_a: VecDeque::new(),
            a_refs: 1,
            b_refs: 1,
        },
    );
    (
        ChannelEndpoint { id, side: 0 },
        ChannelEndpoint { id, side: 1 },
    )
}

/// Add a reference for a duplicated endpoint handle (e.g. `spawn` stdio
/// redirection into a child process).
pub fn endpoint_ref(ep: ChannelEndpoint) {
    let mut channels = CHANNELS.lock();
    if let Some(ch) = channels.get_mut(&ep.id) {
        *ch.refs_mut(ep.side) += 1;
    }
}

/// Drop one endpoint handle reference. Wakes blocked tasks so a peer
/// waiting for data, buffer space or EOF notices the state change.
pub fn endpoint_unref(ep: ChannelEndpoint) {
    {
        let mut channels = CHANNELS.lock();
        let mut remove = false;
        if let Some(ch) = channels.get_mut(&ep.id) {
            let refs = ch.refs_mut(ep.side);
            if *refs > 0 {
                *refs -= 1;
            }
            remove = ch.a_refs == 0 && ch.b_refs == 0;
        }
        if remove {
            channels.remove(&ep.id);
        }
    }
    wake_waiters();
}

/// Try to write up to `data.len()` bytes without blocking. A partial
/// write (`Wrote(n)` with `n < data.len()`) means the queue is now full.
pub fn try_send(ep: ChannelEndpoint, data: &[u8]) -> SendOutcome {
    let outcome = {
        let mut channels = CHANNELS.lock();
        let Some(ch) = channels.get_mut(&ep.id) else {
            return SendOutcome::Closed;
        };
        if ch.refs(ep.peer_side()) == 0 {
            return SendOutcome::Closed;
        }
        if data.is_empty() {
            return SendOutcome::Wrote(0);
        }
        let queue = ch.send_queue_mut(ep.side);
        let space = (CHANNEL_CAPACITY as usize).saturating_sub(queue.len());
        if space == 0 {
            return SendOutcome::WouldBlock;
        }
        let n = space.min(data.len());
        queue.extend(&data[..n]);
        SendOutcome::Wrote(n)
    };
    if let SendOutcome::Wrote(n) = outcome {
        if n > 0 {
            wake_waiters();
        }
    }
    outcome
}

/// Try to read from the endpoint without blocking.
pub fn try_recv(ep: ChannelEndpoint, out: &mut [u8]) -> RecvOutcome {
    let (outcome, freed_space) = {
        let mut channels = CHANNELS.lock();
        let Some(ch) = channels.get_mut(&ep.id) else {
            return RecvOutcome::Eof;
        };
        let peer_closed = ch.refs(ep.peer_side()) == 0;
        let queue = ch.recv_queue_mut(ep.side);
        if !queue.is_empty() && !out.is_empty() {
            let n = out.len().min(queue.len());
            for slot in &mut out[..n] {
                *slot = queue.pop_front().unwrap();
            }
            (RecvOutcome::Read(n), true)
        } else if peer_closed {
            (RecvOutcome::Eof, false)
        } else if out.is_empty() {
            (RecvOutcome::Read(0), false)
        } else {
            (RecvOutcome::WouldBlock, false)
        }
    };
    if freed_space {
        wake_waiters();
    }
    outcome
}

/// Wake tasks blocked on channel sends/receives after queue state changed.
pub fn wake_waiters() {
    crate::scheduler::wake_blocked_on(WaitReason::Channel);
}
