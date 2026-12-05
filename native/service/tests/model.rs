use otools_vpn_service::{
    model::{Profile, Settings},
    store::Store,
};
use serde_json::json;

fn profile() -> Profile {
    serde_json::from_value(json!({
        "id":"office",
        "name":"公司内网",
        "gateway":"https://vpn.example.test:443",
        "username":"user",
        "autoReconnect":true
    }))
    .unwrap()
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
fn runtime_store_replaces_configuration_without_writing_profiles_json() {
    let mut store = Store::empty();
    store.replace(vec![profile()], Settings::default()).unwrap();
    assert_eq!(store.profiles().len(), 1);
    assert_eq!(store.profiles()[0].id, "office");
    store.upsert(profile()).unwrap();
    assert_eq!(store.profiles().len(), 1);
    store.delete("office").unwrap();
    assert!(store.profiles().is_empty());
}

#[test]
fn runtime_store_rejects_duplicate_profile_ids_before_replacing() {
    let mut store = Store::empty();
    let error = store
        .replace(vec![profile(), profile()], Settings::default())
        .unwrap_err();
    assert!(error.to_string().contains("重复连接 ID"));
    assert!(store.profiles().is_empty());
}

#[test]
fn unknown_secret_fields_are_rejected() {
    let mut value = serde_json::to_value(profile()).unwrap();
    value["password"] = json!("DO_NOT_STORE");
    assert!(serde_json::from_value::<Profile>(value).is_err());
}

#[test]
fn runtime_configuration_match_ignores_broker_record_order() {
    let first = profile();
    let mut second = profile();
    second.id = "second".into();
    let mut store = Store::empty();
    store
        .replace(vec![first.clone(), second.clone()], Settings::default())
        .unwrap();
    assert!(store.matches(&[second, first], &Settings::default()));
}
