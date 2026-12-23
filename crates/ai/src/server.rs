//! The server's address: which ones are accepted, and what is shown of them.

use url::{Host, Url};

/// The address of a server with an OpenAI-compatible API, checked. HTTPS or HTTP: with
/// HTTP to another computer the user is warned ([`Address::warning`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    base: Url,
    local: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadAddress {
    /// Not a web address.
    Unreadable,
    /// A name or password in the address: it would end up in the preferences.
    Credentials,
    /// Something after `?` or `#`, which can hold a key too.
    Query,
}

impl Address {
    pub fn parse(text: &str) -> Result<Address, BadAddress> {
        let mut base = Url::parse(text.trim()).map_err(|_| BadAddress::Unreadable)?;
        let local = match base.host() {
            Some(Host::Domain(d)) => d == "localhost",
            Some(Host::Ipv4(a)) => a.is_loopback(),
            Some(Host::Ipv6(a)) => a.is_loopback(),
            None => return Err(BadAddress::Unreadable),
        };
        match base.scheme() {
            "https" | "http" => {}
            _ => return Err(BadAddress::Unreadable),
        }
        if !base.username().is_empty() || base.password().is_some() {
            return Err(BadAddress::Credentials);
        }
        if base.query().is_some() || base.fragment().is_some() {
            return Err(BadAddress::Query);
        }
        // Accept the address of the API or of its chat endpoint, as providers document either.
        let path = base.path().trim_end_matches('/');
        let path = path.strip_suffix("/chat/completions").unwrap_or(path);
        let path = if path.is_empty() { "/v1" } else { path }.to_owned();
        base.set_path(&path);
        Ok(Address { base, local })
    }

    /// Where requests go.
    pub(crate) fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base)
    }

    /// What the user is shown: the host, and the port when it isn't the usual one.
    pub fn host(&self) -> String {
        let host = self.base.host_str().unwrap_or_default();
        match self.base.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.to_owned(),
        }
    }

    /// Scheme, host and port: what a key and the user's agreements belong to.
    pub fn origin(&self) -> String {
        self.base.origin().ascii_serialization()
    }

    /// On this computer.
    pub fn is_local(&self) -> bool {
        self.local
    }

    /// Whether the text and the key go over a network that others could read them on.
    pub fn is_exposed(&self) -> bool {
        !self.local && self.base.scheme() == "http"
    }
}

/// A server that is set up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub address: Address,
    pub model: String,
}

impl Server {
    /// The server for these settings; `None` until both are there and the address is accepted.
    pub fn new(address: &str, model: &str) -> Option<Server> {
        let model = model.trim();
        Some(Server {
            address: Address::parse(address).ok()?,
            model: (!model.is_empty()).then(|| model.to_owned())?,
        })
    }
}
