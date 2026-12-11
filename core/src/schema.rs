//! JSON Schema checks against the vendored public schemas (draft 2020-12).

use serde_json::Value;

/// (file name inside the bundle, schema id, schema text)
const SCHEMAS: &[(&str, &str)] = &[
    ("manifest", include_str!("../schemas/acornbundle-manifest-1.schema.json")),
    ("course", include_str!("../schemas/acorn-export-1.schema.json")),
    ("extras", include_str!("../schemas/acorn-app-extras-1.schema.json")),
    ("runtime_profile", include_str!("../schemas/runtime-profile-1.schema.json")),
    ("translit", include_str!("../schemas/acorn-translit-1.schema.json")),
];

/// Validate `instance` against the named vendored schema. Returns one line
/// per problem (empty when valid).
pub fn validate(kind: &str, instance: &Value) -> Vec<String> {
    let Some((_, text)) = SCHEMAS.iter().find(|(k, _)| *k == kind) else {
        return vec![format!("no vendored schema named {kind}")];
    };
    let schema: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => return vec![format!("vendored schema {kind} is not JSON: {e}")],
    };
    let url = format!("urn:acorn:schema:{kind}");
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    if let Err(e) = compiler.add_resource(&url, schema) {
        return vec![format!("schema {kind}: {e}")];
    }
    let idx = match compiler.compile(&url, &mut schemas) {
        Ok(i) => i,
        Err(e) => return vec![format!("schema {kind} does not compile: {e}")],
    };
    match schemas.validate(instance, idx) {
        Ok(()) => vec![],
        Err(e) => {
            let mut out = vec![];
            collect(&e, &mut out);
            if out.is_empty() {
                out.push(format!("{e}"));
            }
            out
        }
    }
}

fn collect(e: &boon::ValidationError, out: &mut Vec<String>) {
    if e.causes.is_empty() {
        out.push(format!("{}: {}", e.instance_location, e.kind));
    } else {
        for c in &e.causes {
            collect(c, out);
        }
    }
}
