use otools_vpn_helper::plan::{Backend, Plan, Route, apply_transaction, expire};
fn plan() -> Plan {
    serde_json::from_value(serde_json::json!({"lease":"1234567890abcdef1234567890abcdef","routes":["10.0.0.0/8"],"domains":["internal.example"],"dns":["10.0.0.53"],"gateways":["10.2.3.4"]})).unwrap()
}
#[test]
fn protects_gateway_without_changing_physical_routes() {
    let p = plan();
    p.validate().unwrap();
    let routes = p.effective_routes().unwrap();
    assert!(
        !routes
            .iter()
            .any(|r| r.contains("10.2.3.4".parse().unwrap()))
    );
    assert!(
        routes
            .iter()
            .any(|r| r.contains("10.2.3.5".parse().unwrap()))
    );
}
#[test]
fn rejects_shell_injection_default_route_and_noncanonical_cidr() {
    for field in ["domains", "routes"] {
        let mut p = plan();
        if field == "domains" {
            p.domains = vec!["foo\nquit".into()]
        } else {
            p.routes = vec!["0.0.0.0/0".into()]
        };
        assert!(p.validate().is_err());
    }
    let mut p = plan();
    p.routes = vec!["10.1.2.3/8".into()];
    assert!(p.validate().is_err());
}
#[derive(Default)]
struct Fake {
    owned: Vec<Route>,
    fail: usize,
    count: usize,
}
impl Backend for Fake {
    fn add(&mut self, r: &Route) -> anyhow::Result<()> {
        self.count += 1;
        if self.count == self.fail {
            anyhow::bail!("injected failure");
        }
        self.owned.push(r.clone());
        Ok(())
    }
    fn remove_if_owned(&mut self, r: &Route) -> anyhow::Result<()> {
        self.owned.retain(|v| v != r);
        Ok(())
    }
}
#[test]
fn partial_failure_rolls_back_only_successful_mutations() {
    let mut f = Fake {
        fail: 2,
        ..Default::default()
    };
    let r = vec![
        Route::parse("10.0.0.0/24").unwrap(),
        Route::parse("10.1.0.0/24").unwrap(),
    ];
    assert!(apply_transaction(&mut f, &r).is_err());
    assert!(f.owned.is_empty());
}
#[test]
fn lease_expiry_is_bounded() {
    assert!(!expire(107, 100));
    assert!(expire(109, 100));
}
