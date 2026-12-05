pub(crate) mod cache;
pub(crate) mod client;
pub(crate) mod fabric;
pub(crate) mod github;
pub(crate) mod microsoft;
pub(crate) mod modrinth;
pub(crate) mod mojang;

pub(crate) use client::{Error, Https, parse_trusted_url};
