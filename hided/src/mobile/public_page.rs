//! Whether a page's address is one a phone opens by itself (mission-177): an
//! `https` address on the internet. This computer judges it, so the phone is
//! never offered a page only this computer or its network answers; those
//! keep the picture the desktop app takes of them (`page_shot.rs`).
//!
//! The hosts of this machine and of a private network are the desktop's
//! (`isLocalNetworkHost` in `web/src/loopbackHost.ts`), held equal by the
//! cases of `contracts/local-network-hosts.json`. Two more things keep a page
//! from the phone though the desktop reaches it: a tailnet's name, which
//! answers on the tailnet alone, and a name or password in the address.
//! A name is read as it is written, never looked up: one that a resolver
//! answers with a private address fails on the phone and reaches nothing.

use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// The endings of names a resolver answers from the local network.
const LOCAL_ENDINGS: [&str; 7] = [
    ".localhost",
    ".local",
    ".localdomain",
    ".internal",
    ".lan",
    ".home.arpa",
    ".intranet",
];
const TAILNET_ENDING: &str = ".ts.net";

/// Whether `address` is a page a phone may open itself.
pub fn opens_on_the_internet(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && match url.host() {
            Some(Host::Domain(name)) => !local_name(name) && !named_under(name, TAILNET_ENDING),
            Some(Host::Ipv4(address)) => !local_v4(address),
            Some(Host::Ipv6(address)) => !local_v6(address),
            None => false,
        }
}

fn bare(name: &str) -> &str {
    name.strip_suffix('.').unwrap_or(name)
}

fn named_under(name: &str, ending: &str) -> bool {
    bare(name).ends_with(ending)
}

fn local_name(name: &str) -> bool {
    // A name with no dot is the local network's (a router, a build host).
    !bare(name).contains('.') || LOCAL_ENDINGS.iter().any(|ending| named_under(name, ending))
}

fn local_v4(address: Ipv4Addr) -> bool {
    match address.octets() {
        [0 | 10 | 127 | 224..=255, ..] => true,
        [100, second, ..] => (64..=127).contains(&second),
        [169, 254, ..] | [192, 168, ..] | [192, 0, 0, _] | [198, 18 | 19, ..] => true,
        [172, second, ..] => (16..=31).contains(&second),
        _ => false,
    }
}

fn local_v6(address: Ipv6Addr) -> bool {
    let groups = address.segments();
    if address.is_loopback() || address.is_unspecified() {
        return true;
    }
    let first = groups[0];
    if first & 0xffc0 == 0xfe80
        || first & 0xfe00 == 0xfc00
        || first & 0xffc0 == 0xfec0
        || first & 0xff00 == 0xff00
    {
        return true;
    }
    // An IPv4-mapped or IPv4-compatible address and the NAT64 prefix carry an
    // IPv4 address.
    let carries_v4 = address.to_ipv4().is_some() || (first == 0x64 && groups[1] == 0xff9b);
    let [.., a, b, c, d] = address.octets();
    carries_v4 && local_v4(Ipv4Addr::new(a, b, c, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone is offered the hosts the desktop calls public, and never one
    /// it calls local.
    #[test]
    fn a_page_of_this_machine_or_its_network_is_never_offered() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../contracts/local-network-hosts.json"))
                .unwrap();
        let hosts =
            |kind: &str| -> Vec<String> { serde_json::from_value(cases[kind].clone()).unwrap() };
        assert!(!hosts("local").is_empty() && !hosts("public").is_empty());
        for host in hosts("local") {
            assert!(
                !opens_on_the_internet(&format!("https://{host}/a")),
                "{host}"
            );
        }
        for host in hosts("public") {
            assert!(
                opens_on_the_internet(&format!("https://{host}/a")),
                "{host}"
            );
        }
    }

    #[test]
    fn only_a_plain_https_address_is_offered() {
        for address in [
            "http://example.com/",
            "file:///repo/a.html",
            "javascript:alert(1)",
            "example.com",
            "",
            "https://",
            "https://me:secret@example.com/",
            "https://me@example.com/",
            // A tailnet's page answers on the tailnet alone.
            "https://mini.tail1234.ts.net/",
        ] {
            assert!(!opens_on_the_internet(address), "{address}");
        }
        assert!(opens_on_the_internet("https://example.com:8443/a?b=c#d"));
    }
}
