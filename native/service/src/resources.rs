use crate::model::{Profile, valid_domain, validate_cidr};
use ec_compat::config::parse_resource_configuration;
use std::{collections::BTreeSet, net::Ipv4Addr};
pub fn merge(profile: &Profile, xml: &[u8]) -> (Vec<String>, Vec<String>) {
    let mut routes: BTreeSet<String> = profile.routes.iter().cloned().collect();
    let mut domains: BTreeSet<String> = profile
        .domains
        .iter()
        .map(|s| s.trim_start_matches("*.").to_owned())
        .collect();
    if let Ok(config) = parse_resource_configuration(xml) {
        for r in config.resources {
            for host in r.host.split([',', ';', ' ']).filter(|s| !s.is_empty()) {
                if let Ok(ip) = host.parse::<Ipv4Addr>() {
                    if !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast() {
                        routes.insert(format!("{ip}/32"));
                    }
                } else if validate_cidr(host).is_ok() {
                    routes.insert(host.into());
                } else if valid_domain(host) {
                    domains.insert(host.trim_start_matches("*.").into());
                }
            }
        }
    }
    (routes.into_iter().collect(), domains.into_iter().collect())
}
