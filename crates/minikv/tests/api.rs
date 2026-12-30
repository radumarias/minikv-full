//! Made from human/contracts/*.toml by scripts/contracts.py, don't edit.
//!
//! There is nothing to run here. It compiles only if the code has the types and calls of the
//! contracts, so a difference stops the build.
#![allow(dead_code, unused_imports, clippy::all)]
#![cfg(not(loom))]

mod nodes {
    use minikv::nodes::{Node, Out, MAX_NODES};
    use minikv::store::{Disk, Error};

    const _: () = assert!(MAX_NODES == 7);
    fn _out_can() {
        fn needs<T: std::fmt::Debug>() {}
        needs::<Out>();
    }
    fn _out_is_one_of(x: Out) {
        match x {
            Out::Send(x0, x1) => { let _: usize = x0; let _: Vec<u8> = x1; }
            Out::Answer(x0, x1) => { let _: u64 = x0; let _: Vec<u8> = x1; }
        }
    }
    fn _node_calls<D: Disk>() {
        let _: fn(D, usize, usize, u64) -> Result<Node<D>, Error> = Node::<D>::open;
        let _: fn(&mut Node<D>, u64, &[u8]) = Node::<D>::line;
        let _: fn(&mut Node<D>, usize, &[u8]) = Node::<D>::message;
        let _: fn(&mut Node<D>, u64) -> Result<Vec<Out>, Error> = Node::<D>::work;
    }
}

mod store {
    use minikv::store::{Change, Disk, Error, Store, Write, MAX_KEY, MAX_SECONDS, MAX_VALUE};

    const _: () = assert!(MAX_KEY == 1024);
    const _: () = assert!(MAX_VALUE == 1_000_000);
    const _: () = assert!(MAX_SECONDS == 1_000_000_000);
    fn _change_is_one_of(x: Change) {
        match x {
            Change::Put(x0, x1) => { let _: Vec<u8> = x0; let _: Vec<u8> = x1; }
            Change::Del(x0) => { let _: Vec<u8> = x0; }
        }
    }
    fn _write_is_one_of(x: Write) {
        match x {
            Write::Plain(x0) => { let _: Change = x0; }
            Write::PutFor(x0, x1, x2) => { let _: Vec<u8> = x0; let _: Vec<u8> = x1; let _: u64 = x2; }
        }
    }
    fn _error_can() {
        fn needs<T: std::fmt::Debug + std::fmt::Display>() {}
        needs::<Error>();
    }
    fn _error_is_one_of(x: Error) {
        match x {
            Error::Limit(x0) => { let _: &'static str = x0; }
            Error::Damaged(x0) => { let _: String = x0; }
            Error::Io(x0) => { let _: std::io::Error = x0; }
        }
    }
    fn _store_calls<D: Disk>() {
        let _: fn(D) -> Result<Store<D>, Error> = Store::<D>::open;
        let _: fn(D) -> Result<(Store<D>, Option<String>), Error> = Store::<D>::repair;
        let _: fn(&Store<D>) -> u64 = Store::<D>::number;
        let _: fn(&Store<D>, &[u8]) -> Result<Option<Vec<u8>>, Error> = Store::<D>::get;
        let _: fn(&Store<D>) -> Vec<Vec<u8>> = Store::<D>::keys;
        let _: fn(&mut Store<D>, &[Change]) -> Result<u64, Error> = Store::<D>::write;
        let _: fn(&mut Store<D>, &[Write]) -> Result<u64, Error> = Store::<D>::write_timed;
        let _: fn(&mut Store<D>, &[Write]) -> Result<u64, Error> = Store::<D>::write_batch;
        let _: fn(&mut Store<D>, &[u8], &[u8], &[u8]) -> Result<Option<u64>, Error> = Store::<D>::swap;
        let _: fn(&mut Store<D>) -> Result<u64, Error> = Store::<D>::compact;
        let _: fn(&Store<D>, D) -> Result<u64, Error> = Store::<D>::backup;
        let _: fn(&mut Store<D>) -> Result<(), Error> = Store::<D>::refresh;
    }
    fn _disk_calls<T: Disk>() {
        let _: fn(&T, &str) -> std::io::Result<Option<u64>> = T::len;
        let _: fn(&T, &str, u64, &mut [u8]) -> std::io::Result<usize> = T::read;
        let _: fn(&mut T, &str, u64, &[u8]) -> std::io::Result<()> = T::write;
        let _: fn(&mut T, &str, u64) -> std::io::Result<()> = T::cut;
        let _: fn(&mut T, &str) -> std::io::Result<()> = T::sync;
        let _: fn(&mut T, &str, &str) -> std::io::Result<()> = T::rename;
        let _: fn(&mut T, &str, &str) -> std::io::Result<()> = T::link;
        let _: fn(&mut T, &str) -> std::io::Result<()> = T::remove;
        let _: fn(&mut T) -> std::io::Result<()> = T::sync_folder;
        let _: fn(&T) -> u64 = T::now;
    }
}
