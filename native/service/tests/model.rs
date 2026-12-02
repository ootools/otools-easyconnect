use otools_vpn_service::{model::Profile, store::Store};
use serde_json::json;
fn profile() -> Profile {
    serde_json::from_value(json!({"id":"office","name":"公司内网","gateway":"https://vpn.example.test:443","username":"user","autoReconnect":true})).unwrap()
}
#[test]
fn validates_gateway_and_port() {
    assert!(profile().validate().is_ok());
    for value in [
        "http://vpn.test",
        "https://u:p@vpn.test",
        "https://vpn.test/path",
        "https://vpn.test/?token=x",
    ] {
        let mut p = profile();
        p.gateway = value.into();
        assert!(p.validate().is_err(), "{value}");
    }
    let mut p = profile();
    p.socks_port = Some(80);
    assert!(p.validate().is_err());
}
#[test]
fn rejects_invalid_routes_and_profile_ids() {
    let mut p = profile();
    p.id = "../other".into();
    assert!(p.validate().is_err());
    let mut p = profile();
    p.routes = vec!["10.1.0.0/16".into()];
    assert!(p.validate().is_ok());
    p.routes = vec!["10.0.0.1;touch /tmp/bad".into()];
    assert!(p.validate().is_err());
}
#[test]
fn store_roundtrips_without_persisting_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = Store::open(temp.path()).unwrap();
    store.upsert(profile()).unwrap();
    let disk = std::fs::read_to_string(temp.path().join("profiles.json")).unwrap();
    assert!(!disk.contains("password"));
    assert!(!disk.contains("code"));
    assert_eq!(Store::open(temp.path()).unwrap().profiles().len(), 1);
    store.upsert(profile()).unwrap();
    assert_eq!(store.profiles().len(), 1);
    assert_eq!(
        std::fs::metadata(temp.path().join("profiles.json"))
            .unwrap()
            .permissions()
            .readonly(),
        false
    );
}
#[test]
fn unknown_secret_fields_are_rejected() {
    let mut value = serde_json::to_value(profile()).unwrap();
    value["password"] = json!("DO_NOT_STORE");
    assert!(serde_json::from_value::<Profile>(value).is_err());
}
