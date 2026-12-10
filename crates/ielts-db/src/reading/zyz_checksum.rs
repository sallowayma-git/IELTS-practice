use serde_json::Value;

struct Fnv(u32);

impl Fnv {
    fn write(&mut self, text: &str) {
        for unit in text.encode_utf16() {
            self.0 = (self.0 ^ u32::from(unit)).wrapping_mul(16_777_619);
        }
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::String(text) => self.write(&serde_json::to_string(text).expect("JSON string")),
            Value::Number(number) => self
                .write(ryu_js::Buffer::new().format(number.as_f64().expect("finite JSON number"))),
            Value::Bool(boolean) => self.write(if *boolean { "true" } else { "false" }),
            Value::Null => self.write("null"),
            Value::Array(items) => {
                self.write("[");
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        self.write(",");
                    }
                    self.value(item);
                }
                self.write("]");
            }
            Value::Object(object) => {
                self.write("{");
                let mut entries: Vec<_> = object.iter().collect();
                entries
                    .sort_by(|(left, _), (right, _)| left.encode_utf16().cmp(right.encode_utf16()));
                for (index, (key, item)) in entries.into_iter().enumerate() {
                    if index > 0 {
                        self.write(",");
                    }
                    self.write(&serde_json::to_string(key).expect("JSON key"));
                    self.write(":");
                    self.value(item);
                }
                self.write("}");
            }
        }
    }

    fn finish(self) -> String {
        format!("fnv1a-{:08x}", self.0)
    }
}

pub(super) fn value_checksum(value: &Value) -> String {
    let mut hash = Fnv(2_166_136_261);
    hash.value(value);
    hash.finish()
}

pub(super) fn snapshot_checksum(entities: &Value, envelopes: &Value) -> String {
    let mut hash = Fnv(2_166_136_261);
    hash.write("{\"entities\":");
    hash.value(entities);
    hash.write(",\"envelopes\":");
    hash.value(envelopes);
    hash.write("}");
    hash.finish()
}
