//! Stubs that do nothing, so that the tests build and fail.
use std::io;
use std::marker::PhantomData;

pub const MAX_KEY: usize = 1024;
pub const MAX_VALUE: usize = 1_000_000;

#[derive(Clone, Debug)]
pub enum Change {
    Put(Vec<u8>, Vec<u8>),
    Del(Vec<u8>),
}

#[derive(Debug)]
pub enum Error {
    Limit(&'static str),
    Damaged(String),
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

pub trait Disk {
    fn len(&self, name: &str) -> io::Result<Option<u64>>;
    fn read(&self, name: &str, at: u64, into: &mut [u8]) -> io::Result<usize>;
    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> io::Result<()>;
    fn cut(&mut self, name: &str, len: u64) -> io::Result<()>;
    fn sync(&mut self, name: &str) -> io::Result<()>;
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    fn remove(&mut self, name: &str) -> io::Result<()>;
    fn sync_folder(&mut self) -> io::Result<()>;
}

pub struct Store<D: Disk>(PhantomData<D>);

impl<D: Disk> Store<D> {
    pub fn open(_: D) -> Result<Self, Error> {
        Ok(Self(PhantomData))
    }
    pub fn number(&self) -> u64 {
        0
    }
    pub fn get(&self, _: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }
    pub fn keys(&self) -> Vec<Vec<u8>> {
        vec![]
    }
    pub fn write(&mut self, _: &[Change]) -> Result<u64, Error> {
        Ok(0)
    }
    pub fn compact(&mut self) -> Result<u64, Error> {
        Ok(0)
    }
    pub fn refresh(&mut self) -> Result<(), Error> {
        Ok(())
    }
}
