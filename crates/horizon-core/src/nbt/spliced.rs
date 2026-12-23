//! A file root of which one value is written straight as bytes, not from a [`Tag`].
use super::{Limits, NamedTag, Tag, Writer, is_key, size_estimate, size_take};

/// [`super::write_named`] of `root`, with `payload` appending the payload of the root's own `key`
/// in place of the value the tree holds there. That value still names the tag's type, and
/// `size_hint` is about how many bytes `payload` appends. What it appends must be the encoding of
/// a value within the depth limit.
///
/// `None`, for the caller to write the whole tree instead, when `payload` returns false, `root`
/// has no `key`, or the result may break a limit: a root over the byte limit, one with as many
/// bytes as the node limit allows nodes (each takes a byte at least), or one the tree writer
/// refuses.
pub fn write_named_spliced(
    root: &NamedTag,
    limits: Limits,
    key: &str,
    size_hint: usize,
    payload: impl FnOnce(&mut Vec<u8>) -> bool,
) -> Option<Vec<u8>> {
    let Tag::Compound(values) = &root.tag else {
        return None;
    };
    let mut budget = limits.max_bytes;
    let estimate = size_take(&mut budget, size_hint)
        + size_estimate(&root.tag, 0, limits.max_depth, &mut budget);
    let mut bytes = Vec::with_capacity(estimate);
    let mut writer = Writer {
        bytes: &mut bytes,
        start: 0,
        max_len: limits.max_bytes,
        max_nodes: limits.max_nodes,
        max_depth: limits.max_depth,
        nodes: 1,
        empty_long_strings: true,
        canonical_nan: true,
    };
    let mut payload = Some(payload);
    writer.put(&[root.tag.id()]).ok()?;
    writer.string(&root.name).ok()?;
    for (name, value) in values {
        if matches!(value, Tag::End) {
            return None;
        }
        writer.put(&[value.id()]).ok()?;
        writer.string(name).ok()?;
        if is_key(name, key)
            && let Some(payload) = payload.take()
        {
            if !payload(writer.bytes) || writer.bytes.len() > limits.max_bytes {
                return None;
            }
        } else {
            writer.payload(value, 1).ok()?;
        }
    }
    writer.put(&[0]).ok()?;
    (payload.is_none() && bytes.len() < limits.max_nodes).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::{Compound, write_named};
    use super::*;

    fn root(list: Vec<Tag>) -> NamedTag {
        let number = Tag::Double(f64::NAN.to_bits());
        let nested = Tag::compound([("m", Tag::Int(7)), ("n", number)]);
        NamedTag {
            name: "".into(),
            tag: Tag::compound([
                ("a", nested.clone()),
                ("m", Tag::List(list)),
                ("m2", Tag::String("x\0\u{e9}".into())),
                ("z", Tag::List(vec![nested, Tag::Byte(1)])),
            ]),
        }
    }
    fn write(root: &NamedTag, limits: Limits, key: &str) -> Option<Vec<u8>> {
        // Three bytes in a list: type, length, elements.
        write_named_spliced(root, limits, key, 8, |out| {
            out.extend_from_slice(&[1, 0, 0, 0, 3, 4, 5, 6]);
            true
        })
    }

    #[test]
    fn a_spliced_root_is_the_tree_root() {
        let whole = root(vec![Tag::Byte(4), Tag::Byte(5), Tag::Byte(6)]);
        let expected = write_named(&whole, Limits::saved()).unwrap();
        let split = root(Vec::new());
        assert_eq!(
            write(&split, Limits::saved(), "m").as_ref(),
            Some(&expected)
        );

        // At the byte limit it is written, one below neither writer takes it.
        for max_bytes in 0..expected.len() + 2 {
            let limits = Limits {
                max_bytes,
                ..Limits::saved()
            };
            assert_eq!(
                write(&split, limits, "m"),
                write_named(&whole, limits).ok(),
                "{max_bytes} bytes"
            );
        }
        // The node limit is only ever judged too strictly.
        for max_nodes in 0..expected.len() + 2 {
            let limits = Limits {
                max_nodes,
                ..Limits::saved()
            };
            if let Some(bytes) = write(&split, limits, "m") {
                assert_eq!(Some(bytes), write_named(&whole, limits).ok());
            }
        }
    }

    #[test]
    fn what_cannot_be_spliced_is_left_to_the_tree() {
        let split = root(Vec::new());
        assert_eq!(write(&split, Limits::saved(), "missing"), None);
        assert_eq!(
            write_named_spliced(&split, Limits::saved(), "m", 0, |_| false),
            None
        );
        let mut ends = Compound::new();
        ends.insert("a".into(), Tag::End);
        ends.insert("m".into(), Tag::List(Vec::new()));
        for tag in [Tag::Compound(ends), Tag::Int(1)] {
            let root = NamedTag {
                name: "".into(),
                tag,
            };
            assert_eq!(write(&root, Limits::saved(), "m"), None);
        }
    }
}
