//! A transport for the tests: records every transaction, answers reads
//! from a canned reply, and never waits, so the async facades can run
//! with `now`.

extern crate std;

use crate::device_driver::{
    AsyncRegisterInterface, FieldsetMetadata, RegisterInterface, RegisterInterfaceBase,
};
use crate::{AsyncRawFunction, AsyncUnansweredWrite, RawFunction, UnansweredWrite};
use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use std::vec::Vec;

/// Runs a future that never waits (the recorder never does).
pub fn now<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the recorder never waits"),
    }
}

pub type Transaction = (&'static str, u16, Vec<u8>);

#[derive(Default)]
pub struct Recorder {
    pub transactions: Vec<Transaction>,
    pub reply: Vec<u8>,
    /// Which transactions (0-based, in order) fail: recorded as sent,
    /// answered with an error.
    pub failing: Vec<usize>,
}

impl Recorder {
    pub fn replying(reply: &[u8]) -> Self {
        Self {
            reply: reply.to_vec(),
            ..Self::default()
        }
    }

    /// Fails the transactions at `indices`.
    pub fn failing(indices: &[usize]) -> Self {
        Self {
            failing: indices.to_vec(),
            ..Self::default()
        }
    }

    /// Records a transaction; `Err` if it is one of `failing`.
    fn record(&mut self, transaction: Transaction) -> Result<(), ()> {
        let index = self.transactions.len();
        self.transactions.push(transaction);
        if self.failing.contains(&index) {
            Err(())
        } else {
            Ok(())
        }
    }

    fn write(&mut self, address: u16, data: &[u8]) -> Result<(), ()> {
        self.record(("write", address, data.to_vec()))
    }

    fn read(&mut self, address: u16, data: &mut [u8]) -> Result<(), ()> {
        self.record(("read", address, std::vec![0; data.len()]))?;
        data.copy_from_slice(&self.reply[..data.len()]);
        Ok(())
    }

    fn unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), ()> {
        self.record(("unanswered", register, data.to_vec()))
    }

    /// Replies with all of `self.reply`.
    fn raw(&mut self, function: u8, request: &[u8], reply: &mut [u8]) -> Result<usize, ()> {
        self.record(("raw", u16::from(function), request.to_vec()))?;
        reply[..self.reply.len()].copy_from_slice(&self.reply);
        Ok(self.reply.len())
    }
}

impl RegisterInterfaceBase for Recorder {
    type Error = ();
    type AddressType = u16;
}

impl RegisterInterface for Recorder {
    fn write_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), ()> {
        self.write(address, data)
    }

    fn read_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), ()> {
        self.read(address, data)
    }
}

impl AsyncRegisterInterface for Recorder {
    async fn write_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), ()> {
        self.write(address, data)
    }

    async fn read_register(
        &mut self,
        address: u16,
        data: &mut [u8],
        _metadata: &FieldsetMetadata,
    ) -> Result<(), ()> {
        self.read(address, data)
    }
}

impl UnansweredWrite for Recorder {
    fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), ()> {
        self.unanswered(register, data)
    }
}

impl AsyncUnansweredWrite for Recorder {
    async fn write_unanswered(&mut self, register: u16, data: &[u8]) -> Result<(), ()> {
        self.unanswered(register, data)
    }
}

impl RawFunction for Recorder {
    fn raw_function(
        &mut self,
        function: u8,
        request: &[u8],
        reply: &mut [u8],
    ) -> Result<usize, ()> {
        self.raw(function, request, reply)
    }
}

impl AsyncRawFunction for Recorder {
    async fn raw_function(
        &mut self,
        function: u8,
        request: &[u8],
        reply: &mut [u8],
    ) -> Result<usize, ()> {
        self.raw(function, request, reply)
    }
}
