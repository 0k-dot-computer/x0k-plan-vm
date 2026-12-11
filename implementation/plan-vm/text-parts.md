
# Text composition over borrowed inputs

```turtle folio:document
implementation:plan-vm\/text-parts a x0k:Implementation ;
    x0k:status "stable" ;
    x0k:summary "Text composition over borrowed inputs: literal text, whole inputs and scalar-boundary prefixes concatenated once, without carrying the payloads through the value codec." ;
    x0k:concerns "plan", "data", "text", "composition" ;
    x0k:cites implementation:plan-vm\/datum,
        implementation:gallowglass\/text-builder ;
    x0k:implements architecture:core-and-edges ;
    folio:tangleCrate "crates/x0k-plan" ;
    folio:tangleRoot "src/text_parts.rs" .
```

A pure body can choose text composition without copying large or opaque input
payloads through its value codec. The composition value names literal text, a
complete borrowed input, or a Unicode-scalar prefix of a borrowed input.
Concatenation does not interpret these sources. Ordering, headings, separators and repetitions
are the body's policy; this mechanism only checks input indices and copies
UTF-8 bytes, including NULs, once into the output. A prefix ends at a scalar
boundary, retains combining marks as individual scalars, and clamps to the
whole input when its count exceeds the input length. The body chooses the
count; the mechanism neither inserts an ellipsis nor interprets the text.

Payloads are not serialized into the composition value. Their size therefore
does not become the machine codec's per-Text limit. Existing codec limits still
apply to the body's composition value, and ordinary checked allocation applies
to the result. This introduces no world access, formatting language, escaping,
input selection, mutable state, or authorization. A composition cannot name an
input outside the caller's explicitly supplied vector.

<a name="chunk-text-parts"></a><sub>[`src/text_parts.rs`](../../crates/x0k-plan/src/text_parts.rs) · `#text-parts`</sub>

```rust {#text-parts}
//! Closed text composition over borrowed caller values and scalar prefixes.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum TextPart {
    Literal(String),
    Input(usize),
    Prefix(TextPrefix),
}

/// A scalar count over one explicitly supplied input; no payload crosses the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextPrefix {
    pub input: usize,
    pub chars: usize,
}

#[derive(Debug)]
pub enum TextPartsError {
    MissingInput { index: usize, available: usize },
    OutputLengthOverflow,
    Allocation(std::collections::TryReserveError),
}
impl std::fmt::Display for TextPartsError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingInput { index, available } => write!(out,
                "text part input {index} is outside {available} supplied values"),
            Self::OutputLengthOverflow => out.write_str("text composition length overflows address space"),
            Self::Allocation(error) => write!(out, "text composition allocation: {error}"),
        }
    }
}
impl std::error::Error for TextPartsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self { Self::Allocation(error) => Some(error), _ => None }
    }
}
fn source<'a>(part: &'a TextPart, inputs: &[&'a str]) -> Result<&'a str, TextPartsError> {
    match part {
        TextPart::Literal(text) => Ok(text),
        TextPart::Input(index) => input(*index, inputs),
        TextPart::Prefix(prefix) => {
            let text = input(prefix.input, inputs)?;
            let end = text.char_indices().nth(prefix.chars).map(|(index, _)| index)
                .unwrap_or(text.len());
            Ok(&text[..end])
        }
    }
}

fn input<'a>(index: usize, inputs: &[&'a str]) -> Result<&'a str, TextPartsError> {
    inputs.get(index).copied().ok_or(TextPartsError::MissingInput {
        index, available: inputs.len(),
    })
}

/// Validate every source before allocation; reserve once and copy unchanged bytes.
pub fn render(parts: &[TextPart], inputs: &[&str]) -> Result<String, TextPartsError> {
    let mut capacity=0usize;
    for part in parts {
        capacity=capacity.checked_add(source(part,inputs)?.len())
            .ok_or(TextPartsError::OutputLengthOverflow)?;
    }
    let mut output=String::new();
    output.try_reserve_exact(capacity).map_err(TextPartsError::Allocation)?;
    for part in parts { output.push_str(source(part,inputs)?); }
    Ok(output)
}
```

The fixtures check the wire value's closed shape, reference bounds and exact
payload bytes. The large payload remains borrowed; only its small index is
serialized. These checks do not substitute a formatter's own output for the
body's composition policy.

<a name="chunk-tests"></a><sub>[`src/text_parts.rs`](../../crates/x0k-plan/src/text_parts.rs) · `#tests`</sub>

```rust {#tests}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_retains_order_repetition_empty_values_and_raw_bytes() {
        let parts=vec![TextPart::Literal("prefix:".into()),TextPart::Input(1),
            TextPart::Input(0),TextPart::Input(1),TextPart::Input(2)];
        assert_eq!(render(&parts,&["雪", "λ\0", ""]).unwrap(),"prefix:λ\0雪λ\0");
        assert_eq!(render(&[],&[]).unwrap(),"");
        let bad=vec![TextPart::Literal("unused".into()),TextPart::Input(1)];
        assert!(matches!(render(&bad,&["sole"]),Err(TextPartsError::MissingInput {
            index:1,available:1 })));
    }

    #[test]
    fn serialized_parts_are_closed_typed_values() {
        let encoded=serde_json::json!([
            {"kind":"literal","value":"λ\0"},{"kind":"input","value":0}]);
        let parts:Vec<TextPart>=serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parts).unwrap(),encoded);
        assert_eq!(render(&parts,&["opaque: 0.125"]).unwrap(),"λ\0opaque: 0.125");
        for bad in [serde_json::json!({"kind":"input","value":-1}),
            serde_json::json!({"kind":"input","value":0.125}),
            serde_json::json!({"kind":"literal","value":null}),
            serde_json::json!({"kind":"read","value":0}),
            serde_json::json!({"kind":"input","value":0,"extra":true})] {
            assert!(serde_json::from_value::<TextPart>(bad).is_err());
        }
    }

    #[test]
    fn scalar_prefixes_match_an_independent_character_sequence() {
        let examples = ["", "ascii", "λ雪🧭e\u{301}\0tail", "\0", "🧭🧭"];
        for text in examples {
            let characters = text.chars().collect::<Vec<_>>();
            for count in (0..=characters.len()+2).chain([usize::MAX]) {
                let expected = characters[..count.min(characters.len())].iter().collect::<String>();
                let parts = [TextPart::Literal("[".into()),
                    TextPart::Prefix(TextPrefix { input: 1, chars: count }),
                    TextPart::Input(0), TextPart::Prefix(TextPrefix { input: 1, chars: count })];
                assert_eq!(render(&parts, &["separator\0", text]).unwrap(),
                    format!("[{expected}separator\0{expected}"), "{text:?} {count}");
            }
        }
        // Zero length does not excuse an unbound input.
        let parts = [TextPart::Prefix(TextPrefix { input: 2, chars: 0 })];
        assert!(matches!(render(&parts, &["sole"]),
            Err(TextPartsError::MissingInput { index: 2, available: 1 })));
    }

    #[test]
    fn prefix_wire_values_are_closed_and_counts_are_natural() {
        let encoded = serde_json::json!({"kind":"prefix","value":{"input":0,"chars":2}});
        let part: TextPart = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(&part).unwrap(), encoded);
        assert_eq!(render(&[part], &["λ🧭雪"]).unwrap(), "λ🧭");
        for bad in [
            serde_json::json!({"kind":"prefix","value":{"input":0,"chars":-1}}),
            serde_json::json!({"kind":"prefix","value":{"input":-1,"chars":0}}),
            serde_json::json!({"kind":"prefix","value":{"input":0.5,"chars":2}}),
            serde_json::json!({"kind":"prefix","value":{"input":0,"chars":0.5}}),
            serde_json::json!({"kind":"prefix","value":{"input":0}}),
            serde_json::json!({"kind":"prefix","value":{"input":0,"chars":null}}),
            serde_json::json!({"kind":"prefix","value":{"input":0,"chars":2,"extra":true}}),
            serde_json::json!({"kind":"prefix","value":{"input":0,"chars":2},"extra":true}),
        ] { assert!(serde_json::from_value::<TextPart>(bad.clone()).is_err(), "{bad}"); }
    }

    #[test]
    fn bounded_prefixes_of_large_opaque_inputs_keep_the_wire_small() {
        let payload = format!("λ雪🧭e\u{301}\0{}", "z".repeat(crate::codec::MAX_TEXT_BYTES+8));
        let parts = vec![TextPart::Prefix(TextPrefix { input: 0, chars: 6 }),
            TextPart::Literal("|".into()), TextPart::Prefix(TextPrefix { input: 0, chars: 6 })];
        let wire = serde_json::to_vec(&parts).unwrap();
        assert!(wire.len() < 256);
        let restored: Vec<TextPart> = serde_json::from_slice(&wire).unwrap();
        assert_eq!(render(&restored, &[&payload]).unwrap(), "λ雪🧭e\u{301}\0|λ雪🧭e\u{301}\0");
    }

    #[test]
    fn opaque_payloads_larger_than_the_wire_text_limit_are_not_reencoded() {
        let payload=format!("{}\0end", "λ".repeat(crate::codec::MAX_TEXT_BYTES/2+8));
        assert!(payload.len()>crate::codec::MAX_TEXT_BYTES);
        let parts=vec![TextPart::Input(0),TextPart::Literal("\n---\n".into()),TextPart::Input(0)];
        let wire=serde_json::to_vec(&parts).unwrap();
        assert!(wire.len()<256,"only the composition crosses the wire");
        let restored:Vec<TextPart>=serde_json::from_slice(&wire).unwrap();
        let answer=render(&restored,&[&payload]).unwrap();
        assert_eq!(answer,format!("{payload}\n---\n{payload}"));
        assert_eq!(answer.len(),payload.len()*2+5);
    }
}
```
