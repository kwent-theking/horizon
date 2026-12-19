//! `layout(offset = N)` on a member of a buffer or uniform block (GLSL 4.60, 4.4.5; core since
//! 4.40). naga's frontend refuses a layout qualifier there ("Expected Void, Struct or a type,
//! found Layout"). The qualifier is taken out of the source, which keeps its lines, and once naga
//! has laid the block out the member moves to its offset, the members after it with it.

use std::collections::BTreeMap;

use super::ConstantSize;
use super::scan::{is_ident, significant};
use crate::macros::lex;

/// A block member given an explicit offset.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct MemberOffset {
    /// The block's name (`buffer Lists {`), which naga gives its struct.
    block: String,
    member: String,
    offset: u32,
}

/// `text` with the `layout(offset = N)` of its block members blanked, and the offsets they ask
/// for; `None` when it has none. A qualifier with anything beside `offset`, or one on a member
/// declared with others (`uint a, b;`), is left for naga to refuse as before.
pub(super) fn strip(text: &str) -> Option<(String, Vec<MemberOffset>)> {
    if !text.contains("offset") {
        return None;
    }
    let mut tokens: Vec<String> = lex(text).into_iter().map(str::to_owned).collect();
    let sig: Vec<usize> = (0..tokens.len())
        .filter(|&i| significant(&tokens[i]))
        .collect();
    let mut blanks = Vec::new();
    let mut offsets = Vec::new();
    {
        let words: Vec<&str> = sig.iter().map(|&i| tokens[i].as_str()).collect();
        let mut block = None;
        let mut depth = 0usize;
        let mut k = 0;
        while k < words.len() {
            match words[k] {
                "{" => {
                    if depth == 0
                        && k >= 2
                        && matches!(words[k - 2], "buffer" | "uniform")
                        && is_ident(words[k - 1])
                    {
                        block = Some(words[k - 1]);
                    }
                    depth += 1;
                }
                "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        block = None;
                    }
                }
                "layout" if depth == 1 => {
                    if let Some(block) = block
                        && let Some((close, offset, member)) = member_offset(&words, k)
                    {
                        blanks.push(sig[k]..=sig[close]);
                        offsets.push(MemberOffset {
                            block: block.to_owned(),
                            member: member.to_owned(),
                            offset,
                        });
                        k = close;
                    }
                }
                _ => {}
            }
            k += 1;
        }
    }
    if offsets.is_empty() {
        return None;
    }
    for range in blanks {
        for t in &mut tokens[range] {
            t.retain(|c| c == '\n');
        }
    }
    Some((tokens.concat(), offsets))
}

/// At the `layout` word `at`: the word index of the `)` closing a lone `offset = N` qualifier,
/// N, and the name of the member it stands before.
fn member_offset<'w>(words: &[&'w str], at: usize) -> Option<(usize, u32, &'w str)> {
    if words.get(at + 1..at + 4)? != ["(", "offset", "="] {
        return None;
    }
    let mut depth = 0usize;
    let close = (at + 4..words.len()).find(|&k| match words[k] {
        "(" => {
            depth += 1;
            false
        }
        ")" if depth > 0 => {
            depth -= 1;
            false
        }
        ")" | "," => true,
        _ => false,
    })?;
    if words[close] != ")" {
        return None;
    }
    let offset = ConstantSize::eval(&words[at + 4..close], &BTreeMap::new())?;
    let end = (close + 1..words.len()).find(|&k| matches!(words[k], ";" | "," | "{" | "}"))?;
    if words[end] != ";" {
        return None;
    }
    let declarator = &words[close + 1..end];
    let name_end = declarator
        .iter()
        .position(|w| *w == "[")
        .unwrap_or(declarator.len());
    let name = *declarator[..name_end].last().filter(|w| is_ident(w))?;
    Some((close, offset, name))
}

/// Each member of `offsets` moved to its offset in `module`'s struct for its block, and the
/// members after it by as much. An offset GLSL refuses too (4.4.5) is refused: one before where
/// the member would start, or not a multiple of its alignment.
pub(super) fn apply(module: &mut naga::Module, offsets: &[MemberOffset]) -> Result<(), String> {
    for wanted in offsets {
        let mut layouter = naga::proc::Layouter::default();
        layouter
            .update(module.to_ctx())
            .map_err(|e| e.to_string())?;
        let found = module
            .types
            .iter()
            .find_map(|(handle, ty)| match &ty.inner {
                naga::TypeInner::Struct { members, span }
                    if ty.name.as_deref() == Some(wanted.block.as_str()) =>
                {
                    let at = members
                        .iter()
                        .position(|m| m.name.as_deref() == Some(wanted.member.as_str()))?;
                    Some((handle, ty.name.clone(), members.clone(), *span, at))
                }
                _ => None,
            });
        let Some((handle, name, mut members, span, at)) = found else {
            return Err(format!(
                "`{}` of block `{}` has `layout(offset = {})`, but the translated block has no \
                 such member",
                wanted.member, wanted.block, wanted.offset
            ));
        };
        let start = members[at].offset;
        let alignment = layouter[members[at].ty].alignment;
        if wanted.offset < start || alignment.round_up(wanted.offset) != wanted.offset {
            return Err(format!(
                "`layout(offset = {})` on `{}` of block `{}`: the offset must be at least {start}, \
                 where the member would start, and a multiple of {alignment}",
                wanted.offset, wanted.member, wanted.block
            ));
        }
        let shift = wanted.offset - start;
        if shift == 0 {
            continue;
        }
        for member in &mut members[at..] {
            member.offset += shift;
        }
        let span = layouter[handle].alignment.round_up(span + shift);
        module.types.replace(
            handle,
            naga::Type {
                name,
                inner: naga::TypeInner::Struct { members, span },
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MemberOffset, strip};
    use crate::{Macros, Pack, preprocess, translate_compute};

    fn compute(csh: &str) -> Result<crate::ComputeProgram, Vec<crate::Error>> {
        let pack = Pack::from_zip_bytes(
            "offsets.zip",
            crate::pack::tests::zip(&[("shaders/setup.csh", csh)]),
        )
        .unwrap();
        translate_compute(&preprocess(&pack, "setup.csh", &Macros::standard()))
    }

    /// The member's offset in the translated block, as naga laid it out.
    fn offset_of(module: &naga::Module, block: &str, member: &str) -> Option<u32> {
        module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, .. } if ty.name.as_deref() == Some(block) => members
                .iter()
                .find(|m| m.name.as_deref() == Some(member))
                .map(|m| m.offset),
            _ => None,
        })
    }

    #[test]
    fn the_qualifier_leaves_the_source_but_not_its_lines() {
        let text = "layout(std430, binding = 1) buffer Lists {\n    uint count;\n    \
                    layout(offset = 4 * 256) uint items[];\n} lists;\nuniform float offset;\n";
        let (stripped, offsets) = strip(text).expect("one offset");
        assert_eq!(
            offsets,
            [MemberOffset {
                block: "Lists".into(),
                member: "items".into(),
                offset: 1024,
            }]
        );
        assert!(!stripped.contains("offset ="), "{stripped}");
        assert!(stripped.contains("uint items[];"), "{stripped}");
        assert_eq!(stripped.lines().count(), text.lines().count());
        // A qualifier with more than `offset`, or outside a block, is not this rewrite's.
        assert!(strip("layout(offset = 4, align = 16) uniform B { uint a; };").is_none());
        assert!(strip("buffer B { layout(offset = 8, align = 16) uint a; };").is_none());
        assert!(strip("buffer B { layout(offset = 8) uint a, b; };").is_none());
    }

    /// #25346: Ray's shared buffers put a member at an offset past where it would start.
    #[test]
    fn a_member_moves_to_its_offset_with_the_members_after_it() {
        let c = compute(
            "#version 430\nlayout(local_size_x = 64) in;\n\
             layout(std430, binding = 1) buffer Lists {\n    uint count;\n    \
             layout(offset = 1024) uint items[];\n} lists;\n\
             layout(std430, binding = 2) buffer Pair {\n    uint first;\n    \
             layout(offset = 16) uint second;\n    uint third;\n};\n\
             void main() {\n    lists.items[gl_LocalInvocationIndex] = lists.count + first;\n    \
             third = second;\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(offset_of(&c.module, "Lists", "count"), Some(0));
        assert_eq!(offset_of(&c.module, "Lists", "items"), Some(1024));
        assert_eq!(offset_of(&c.module, "Pair", "second"), Some(16));
        assert_eq!(offset_of(&c.module, "Pair", "third"), Some(20));
    }

    #[test]
    fn an_offset_glsl_refuses_is_refused() {
        for (member, wanted) in [
            ("layout(offset = 2) uint items[];", "a multiple of 4"),
            ("layout(offset = 0) uint items[];", "at least 16"),
        ] {
            let csh = format!(
                "#version 430\nlayout(local_size_x = 1) in;\n\
                 layout(std430, binding = 1) buffer Lists {{\n    uvec4 head;\n    {member}\n}} lists;\n\
                 void main() {{\n    lists.items[0] = lists.head.x;\n}}\n"
            );
            let errors = compute(&csh)
                .err()
                .unwrap_or_else(|| panic!("`{member}` translated"));
            assert!(
                errors
                    .iter()
                    .any(|e| e.message.contains("layout(offset") && e.message.contains(wanted)),
                "`{wanted}` in {errors:?}"
            );
        }
    }
}
