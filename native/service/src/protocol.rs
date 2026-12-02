use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Deserialize)]
pub struct Request {
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}
#[derive(Serialize)]
pub struct RpcError {
    pub code: String,
    pub message: String,
}
pub fn response(id: Value, result: Result<Value, RpcError>) -> Value {
    match result {
        Ok(value) => serde_json::json!({"id":id,"result":value}),
        Err(error) => serde_json::json!({"id":id,"error":error}),
    }
}
