//! # Canned net module
//!
//! [`NetCanned`], a net module for test catalogues: every connection
//! opens, every write is kept, and each read hands the next canned
//! response whole, the end of the stream once none is left, or fails when
//! the module is set failing.

use std::collections::VecDeque;

use io_free::{
    app::{self, Serve, ServeAsync},
    buffer::HostBuffers,
    net::{
        Handle, Net, NetClose, NetError, NetIo, NetRead, NetWrite, NetYield,
        connect::{NetConnect, NetConnectTo},
        tls::NetTlsUpgrade,
    },
    pump::Answer,
    slot,
    vocab::Yields,
};

/// The responses left, and what the module saw.
#[derive(Debug, Default)]
pub struct NetCanned {
    /// The responses to hand, one per read, in order.
    pub responses: VecDeque<Vec<u8>>,
    /// Whether every read fails with the end of the stream.
    pub failing: bool,
    /// Every byte written, every stream together.
    pub written: Vec<u8>,
    /// Every connection opened, the first answered with `Handle(0)`.
    pub connects: Vec<NetConnectTo>,
}

impl app::Module<'_> for NetCanned {
    type Vocab = Net;
    type View = ();

    fn new((): ()) -> Self {
        Self::default()
    }
}

impl<V: NetIo> Serve<Net, V> for NetCanned {
    fn serve<B: HostBuffers>(&mut self, ask: NetYield, mut answer: Answer<'_, V, B>) {
        match ask {
            NetYield::Connect(to) => {
                let handle = Handle(self.connects.len() as u32);
                self.connects.push(to);
                answer.reply(<V as Yields<NetConnect>>::reply(Ok(handle)));
            }
            NetYield::TlsUpgrade(_) => {
                answer.reply(<V as Yields<NetTlsUpgrade>>::reply(Ok(())));
            }
            NetYield::Write(params) => {
                self.written.extend_from_slice(&params.bytes);
                answer.reply(<V as Yields<NetWrite>>::reply(Ok(())));
            }
            NetYield::Close(handle) => {
                answer.buffers().remove(handle);
                answer.reply(<V as Yields<NetClose>>::reply(Ok(())));
            }
            NetYield::Read(_) if self.failing => {
                answer.fail::<NetRead>(NetError::Eof);
            }
            NetYield::Read(params) => {
                let handle = params.handle;
                let response = self.responses.pop_front().unwrap_or_default();
                let mut rest = response.as_slice();

                loop {
                    let spare = answer.spare(handle).expect("read buffer full");
                    let n = spare.len().min(rest.len());
                    spare[..n].copy_from_slice(&rest[..n]);
                    rest = &rest[n..];

                    if rest.is_empty() {
                        break answer.filled(handle, n);
                    }

                    answer.buffers().filled(handle, n);
                }
            }
            _ => panic!("unexpected network request"),
        }
    }
}

impl<V: NetIo> ServeAsync<Net, V> for NetCanned {
    async fn serve<B: HostBuffers>(&mut self, ask: NetYield, answer: Answer<'_, V, B>) {
        Serve::serve(self, ask, answer)
    }
}

/// The module a test catalogue reads.
pub type Module<'a> = NetCanned;

/// Its slot.
pub type Slot = slot::Net;
