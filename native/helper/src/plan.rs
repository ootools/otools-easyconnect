use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, net::Ipv4Addr};
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Route {
    pub network: Ipv4Addr,
    pub prefix: u8,
}
impl Route {
    pub fn parse(s: &str) -> Result<Self> {
        let (a, p) = s
            .split_once('/')
            .ok_or_else(|| anyhow::anyhow!("IPv4 CIDR required"))?;
        let network: Ipv4Addr = a.parse()?;
        let prefix: u8 = p.parse()?;
        ensure!(
            (1..=32).contains(&prefix),
            "default/invalid route forbidden"
        );
        let r = Self { network, prefix };
        ensure!(
            u32::from(network) & r.mask() == u32::from(network),
            "canonical CIDR required"
        );
        ensure!(
            !r.overlaps("127.0.0.0/8")
                && !r.overlaps("0.0.0.0/8")
                && !r.overlaps("224.0.0.0/3")
                && !r.overlaps("169.254.0.0/16"),
            "protected network"
        );
        Ok(r)
    }
    fn mask(&self) -> u32 {
        u32::MAX << (32 - self.prefix)
    }
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & self.mask() == u32::from(self.network)
    }
    fn overlaps(&self, s: &str) -> bool {
        let (a, p) = s.split_once('/').unwrap();
        let ip = a.parse::<Ipv4Addr>().unwrap();
        let prefix = p.parse::<u8>().unwrap();
        let mask = u32::MAX << (32 - self.prefix.min(prefix));
        u32::from(self.network) & mask == u32::from(ip) & mask
    }
    pub fn cidr(&self) -> String {
        format!("{}/{}", self.network, self.prefix)
    }
    fn exclude(self, ip: Ipv4Addr, out: &mut Vec<Self>) {
        if !self.contains(ip) {
            out.push(self);
            return;
        }
        if self.prefix == 32 {
            return;
        }
        let prefix = self.prefix + 1;
        let a = Self {
            network: self.network,
            prefix,
        };
        let b = Self {
            network: Ipv4Addr::from(u32::from(self.network) | (1 << (32 - prefix))),
            prefix,
        };
        a.exclude(ip, out);
        b.exclude(ip, out);
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub lease: String,
    pub routes: Vec<String>,
    pub domains: Vec<String>,
    pub dns: Vec<Ipv4Addr>,
    pub gateways: Vec<Ipv4Addr>,
}
impl Plan {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.lease.len() == 32 && self.lease.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid lease"
        );
        ensure!(
            !self.routes.is_empty()
                && self.routes.len() <= 128
                && self.domains.len() <= 128
                && self.dns.len() <= 8
                && !self.gateways.is_empty()
                && self.gateways.len() <= 256,
            "invalid plan size"
        );
        for route in &self.routes {
            Route::parse(route)?;
        }
        for d in &self.domains {
            ensure!(
                !d.is_empty()
                    && d.len() <= 253
                    && d.split('.').all(|p| !p.is_empty()
                        && p.len() <= 63
                        && !p.starts_with('-')
                        && !p.ends_with('-')
                        && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')),
                "invalid domain"
            );
        }
        for ip in self.dns.iter().chain(&self.gateways) {
            ensure!(
                !ip.is_unspecified()
                    && !ip.is_loopback()
                    && !ip.is_multicast()
                    && !ip.is_broadcast(),
                "invalid IP"
            );
        }
        ensure!(
            self.domains.is_empty() || !self.dns.is_empty(),
            "domain routing requires VPN DNS"
        );
        ensure!(
            !self.dns.iter().any(|ip| self.gateways.contains(ip)),
            "DNS cannot share bypassed gateway address"
        );
        Ok(())
    }
    pub fn effective_routes(&self) -> Result<Vec<Route>> {
        self.validate()?;
        let mut routes = self
            .routes
            .iter()
            .map(|s| Route::parse(s))
            .collect::<Result<Vec<_>>>()?;
        for dns in &self.dns {
            routes.push(Route::parse(&format!("{dns}/32"))?);
        }
        for ip in &self.gateways {
            let mut next = vec![];
            for route in routes {
                route.exclude(*ip, &mut next);
            }
            routes = next;
            ensure!(routes.len() <= 8192, "too many split routes");
        }
        Ok(routes
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }
}
pub trait Backend {
    fn add(&mut self, route: &Route) -> Result<()>;
    fn remove_if_owned(&mut self, route: &Route) -> Result<()>;
}
pub fn apply_transaction<B: Backend>(backend: &mut B, routes: &[Route]) -> Result<()> {
    let mut applied = vec![];
    for route in routes {
        if let Err(error) = backend.add(route) {
            for r in applied.iter().rev() {
                backend.remove_if_owned(r)?;
            }
            return Err(error);
        }
        applied.push(route.clone());
    }
    Ok(())
}
pub fn expire(now: u64, last: u64) -> bool {
    now.saturating_sub(last) >= 8
}
