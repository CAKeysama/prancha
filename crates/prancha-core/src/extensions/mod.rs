//! Extensões de fontes de leitura: repositórios, execução em WebAssembly e downloads.

pub mod address;
pub mod chapter_feed;
pub mod dns_proxy;
pub mod doh;
pub mod downloads;
pub mod failure;
pub mod identity;
pub mod install;
pub mod migrate;
pub mod mihon_store;
pub mod minors;
pub mod net;
pub mod page_cache;
pub mod page_queue;
pub mod reading;
pub mod recommended;
pub mod repository;
pub mod runtime;
pub mod signing;
pub mod similar;
pub mod solver;
pub mod sources;
pub mod suggestions;
pub mod mihon;
#[cfg(not(target_os = "android"))]
pub mod suwayomi;
// No Android as extensões do Mihon rodam dentro do app, e este módulo ocupa o lugar do Suwayomi.
#[cfg(target_os = "android")]
pub use mihon as suwayomi;
pub mod updates;
