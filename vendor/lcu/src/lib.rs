//! The League Client Update (LCU) API, reached from outside the client.
//!
//! [`discover`] finds the running client and its credentials, [`Lcu`] issues authenticated REST
//! calls and [`subscribe`] opens the WAMP event socket. Both pin TLS to Riot's own root
//! certificate; nothing here trusts the system store.

mod credentials;
mod error;
mod events;
mod http;
#[cfg(windows)]
mod process;
mod tls;

pub use credentials::{
    Credentials, DiscoverError, discover, discover_riot_client, parse_command_line, parse_lockfile,
    parse_riot_client_command_line,
};
pub use error::Error;
pub use events::{Event, EventKind, EventStream, subscribe, subscription_name};
pub use http::Lcu;
pub use reqwest::Method;

/// Separate, unauthenticated loopback clock transport. Reuse only the Riot
/// trust configuration, never the LCU's connection pool or request headers.
pub fn game_clock_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .tls_backend_preconfigured((*tls::config()).clone())
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_millis(850))
        .build()
}
