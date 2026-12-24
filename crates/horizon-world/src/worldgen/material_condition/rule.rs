//! Compiled material rule composition, sharing the condition worker's context.
use super::{
    CachedNoise, Compiled, Context, DepthRange, Facts, Kind, MaterialCondition, MaterialConditions,
    MaterialSurfaceQueries, PossibleBiomes, density::MaterialDensitySources, gradient_holds,
};
use crate::{registry::BlockStateId, worldgen::DecodeError};
use horizon_core::{
    density::{DensitySampler, SamplerContext},
    noise::{DensityVolume, Noise},
    position::BlockPos,
    random::{PositionalRandom, RandomSource},
};
use std::{borrow::Cow, ops::Range, sync::Arc};

#[derive(Clone, Debug)]
pub enum MaterialRule {
    Block(BlockStateId),
    Reference(Arc<MaterialRule>),
    /// Density roots must be compiled for the same world and sampler context.
    OreVein {
        ore: BlockStateId,
        raw_ore: BlockStateId,
        filler: BlockStateId,
        raw_ore_chance: f32,
        density: Arc<dyn DensitySampler>,
        richness: Arc<dyn DensitySampler>,
        filler_gap: Arc<dyn DensitySampler>,
        /// Inclusive y bounds outside which `density` is never positive, so
        /// the vein places nothing there (`DensityGraph::positive_y_bounds`);
        /// `[i32::MIN, i32::MAX]` when unknown.
        positive_y: [i32; 2],
        /// Whether each of `density`, `richness`, `filler_gap` ignores Y
        /// (vanilla `DensityFunction.domainAxes` without the Y bit), which
        /// selects the 2D prefill plane in `PrefillableDensityGetter`.
        two_d: [bool; 3],
    },
    Sequence(Vec<MaterialRule>),
    Condition {
        if_true: MaterialCondition,
        then_run: Box<MaterialRule>,
    },
    /// Vanilla calls this rule "bandlands"; it queries terracotta bands.
    Bandlands,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialRuleError {
    UnknownRule,
    UnknownCondition,
    MissingBiomeProvider,
    BiomeQueryFailed,
    MissingBiome,
    CachedConditionUnavailable,
    MissingBandProvider,
    MissingDensityProvider,
    Density(horizon_core::density::SampleError),
    InvalidBandIndex,
}
impl std::fmt::Display for MaterialRuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Self::Density(error) = self {
            return error.fmt(f);
        }
        f.write_str(match self {
            Self::Density(_) => unreachable!(),
            Self::MissingDensityProvider => "missing material density provider",
            Self::UnknownRule => "unknown material rule",
            Self::UnknownCondition => "unknown material condition",
            Self::MissingBiomeProvider => "missing material biome provider",
            Self::BiomeQueryFailed => "material biome lookup failed",
            Self::MissingBiome => "material position has no biome",
            Self::CachedConditionUnavailable => "condition was updated without a cached result",
            Self::MissingBandProvider => "missing material band provider",
            Self::InvalidBandIndex => "negative material band index",
        })
    }
}
impl std::error::Error for MaterialRuleError {}
impl From<horizon_core::density::SampleError> for MaterialRuleError {
    fn from(error: horizon_core::density::SampleError) -> Self {
        Self::Density(error)
    }
}

pub(super) enum CompiledRule<R: RandomSource> {
    Empty,
    Block(BlockStateId),
    OreVein {
        blocks: [BlockStateId; 3],
        raw_ore_chance: f32,
        densities: [usize; 3],
        random: R::Positional,
        positive_y: [i32; 2],
        two_d: [bool; 3],
    },
    Sequence(Vec<Self>),
    Condition {
        condition: Compiled<R>,
        rule: Box<Self>,
    },
    Bandlands,
}
impl<R: RandomSource> CompiledRule<R> {
    fn compile<S: MaterialSurfaceQueries>(
        rule: MaterialRule,
        root: &R::Positional,
        context: &mut Context<S>,
        depth: usize,
        nodes: &mut usize,
    ) -> Result<Self, DecodeError> {
        *nodes += 1;
        if depth >= 256 || *nodes > 65536 {
            return Err(DecodeError::Field("material rule size"));
        }
        Ok(match rule {
            MaterialRule::Block(block) => Self::Block(block),
            MaterialRule::Reference(value) => {
                return Self::compile((*value).clone(), root, context, depth + 1, nodes);
            }
            MaterialRule::OreVein {
                ore,
                raw_ore,
                filler,
                raw_ore_chance,
                density,
                richness,
                filler_gap,
                positive_y,
                two_d,
            } => {
                let revision = |i: usize| {
                    if two_d[i] {
                        context.column_revision
                    } else {
                        context.block_revision
                    }
                };
                let density =
                    context
                        .surface
                        .bind_density_rows(density, true, two_d[0], revision(0))?;
                let richness =
                    context
                        .surface
                        .bind_density_rows(richness, true, two_d[1], revision(1))?;
                let gap =
                    context
                        .surface
                        .bind_density_rows(filler_gap, false, two_d[2], revision(2))?;
                let random = root.from_hash_of("minecraft:ore").fork_positional();
                Self::OreVein {
                    blocks: [ore, raw_ore, filler],
                    raw_ore_chance,
                    densities: [density, richness, gap],
                    random,
                    positive_y,
                    two_d,
                }
            }
            MaterialRule::Bandlands => Self::Bandlands,
            MaterialRule::Condition { if_true, then_run } => {
                // Compile the predicate before the nested rule, regardless of
                // whether the predicate will match any subsequent position.
                let condition = Compiled::compile(if_true, root, context, depth + 1)?;
                let rule = Box::new(Self::compile(*then_run, root, context, depth + 1, nodes)?);
                // Compile both sides first: binding and errors must retain their order.
                match condition.constant_result() {
                    Some(false) => Self::Empty,
                    Some(true) => *rule,
                    None => Self::Condition { condition, rule },
                }
            }
            MaterialRule::Sequence(mut children) => {
                if children.len() == 1 {
                    return Self::compile(children.pop().unwrap(), root, context, depth + 1, nodes);
                }
                let mut result = Vec::with_capacity(children.len());
                for child in children {
                    let child = Self::compile(child, root, context, depth + 1, nodes)?;
                    if !matches!(child, Self::Empty) {
                        result.push(child);
                    }
                }
                match result.len() {
                    0 => Self::Empty,
                    1 => result.pop().unwrap(),
                    _ => Self::Sequence(result),
                }
            }
        })
    }
    fn apply<S: MaterialSurfaceQueries>(
        &mut self,
        position: BlockPos,
        context: &mut Context<S>,
    ) -> Result<Option<BlockStateId>, MaterialRuleError> {
        match self {
            Self::Empty => Ok(None),
            Self::Block(block) => Ok(Some(*block)),
            Self::OreVein {
                blocks,
                raw_ore_chance,
                densities,
                random,
                positive_y: [low, high],
                two_d,
            } => {
                // The density is never positive there, and the chunk's volume
                // need not hold it (`MaterialRule::ore_vein_rows`).
                let [first, last] = context.vein_rows;
                if context.position.y < first.max(*low) || context.position.y > last.min(*high) {
                    return Ok(None);
                }
                // Densities use the context; randomness uses application coordinates.
                let revision = |i: usize| {
                    if two_d[i] {
                        context.column_revision
                    } else {
                        context.block_revision
                    }
                };
                let density =
                    context
                        .surface
                        .density(densities[0], context.position, revision(0))?;
                if density <= 0.0 {
                    return Ok(None);
                }
                let mut random = random.at(position);
                if random.next_float() > density {
                    return Ok(None);
                }
                let richness =
                    context
                        .surface
                        .density(densities[1], context.position, revision(1))?;
                if random.next_float() < richness
                    && context
                        .surface
                        .density(densities[2], context.position, revision(2))?
                        < 0.0
                {
                    Ok(Some(if random.next_float() < *raw_ore_chance {
                        blocks[1]
                    } else {
                        blocks[0]
                    }))
                } else {
                    Ok(Some(blocks[2]))
                }
            }
            Self::Bandlands => context.surface.band(position).map(Some),
            Self::Condition { condition, rule } => {
                if condition.test(context)? {
                    rule.apply(position, context)
                } else {
                    Ok(None)
                }
            }
            Self::Sequence(children) => {
                for child in children {
                    // A condition's test, in the loop: most children are one
                    // condition, so this saves a call and a dispatch each.
                    let child = match child {
                        Self::Condition { condition, rule } => {
                            if !condition.test(context)? {
                                continue;
                            }
                            &mut **rule
                        }
                        child => child,
                    };
                    if let Some(block) = child.apply(position, context)? {
                        return Ok(Some(block));
                    }
                }
                Ok(None)
            }
        }
    }
    /// Retained cache budget units for this rule tree: AST nodes plus owned
    /// biome-mask / biome-name storage inside every condition.
    fn retained_cost(&self) -> usize {
        match self {
            Self::Empty | Self::Block(_) | Self::OreVein { .. } | Self::Bandlands => 1,
            Self::Condition { condition, rule } => 1usize
                .saturating_add(condition.retained_cost())
                .saturating_add(rule.retained_cost()),
            Self::Sequence(children) => children.iter().fold(1usize, |acc, child| {
                acc.saturating_add(child.retained_cost())
            }),
        }
    }
    /// Whether some condition of it is decided by knowing the block's biome.
    fn asks_biome(&self) -> bool {
        match self {
            Self::Condition { condition, rule } => condition.asks_biome() || rule.asks_biome(),
            Self::Sequence(children) => children.iter().any(Self::asks_biome),
            Self::Empty | Self::Block(_) | Self::OreVein { .. } | Self::Bandlands => false,
        }
    }
    /// The first y of each band in which this rule specialises differently
    /// from the band below, unordered, whether the preliminary surface is
    /// asked for, and the distinct floor `StoneDepth` ranges.
    fn inputs(&self, starts: &mut Vec<i32>, surface: &mut bool, floors: &mut Vec<DepthRange>) {
        match self {
            Self::Condition { condition, rule } => {
                condition.inputs(starts, surface, floors);
                rule.inputs(starts, surface, floors);
            }
            Self::Sequence(children) => {
                for child in children {
                    child.inputs(starts, surface, floors);
                }
            }
            Self::OreVein {
                positive_y: [low, high],
                ..
            } if low <= high => {
                if *low != i32::MIN {
                    starts.push(*low);
                }
                if *high != i32::MAX {
                    starts.push(high + 1);
                }
            }
            _ => {}
        }
    }
}
impl<R: RandomSource> CompiledRule<R>
where
    R::Positional: Clone,
{
    /// This rule where `facts` hold: conditions they decide are folded away,
    /// with what can no longer produce a block, and a sequence stops at its
    /// first child that always produces one. For every position the facts
    /// cover it gives the block the whole rule gives.
    fn specialize(&self, facts: Facts) -> Self {
        match self {
            Self::Empty => Self::Empty,
            Self::Block(block) => Self::Block(*block),
            Self::Bandlands => Self::Bandlands,
            Self::OreVein {
                blocks,
                raw_ore_chance,
                densities,
                random,
                positive_y: [low, high],
                two_d,
            } => {
                // A non-positive density returns before the vein's
                // positional random is drawn: nothing else is consumed.
                if low > high || facts.high < *low || facts.low > *high {
                    return Self::Empty;
                }
                Self::OreVein {
                    blocks: *blocks,
                    raw_ore_chance: *raw_ore_chance,
                    densities: *densities,
                    random: random.clone(),
                    positive_y: [*low, *high],
                    two_d: *two_d,
                }
            }
            Self::Condition { condition, rule } => match condition.decided(facts) {
                Some(false) => Self::Empty,
                Some(true) => rule.specialize(facts),
                None => match rule.specialize(facts) {
                    Self::Empty => Self::Empty,
                    rule => Self::Condition {
                        condition: condition.clone(),
                        rule: Box::new(rule),
                    },
                },
            },
            Self::Sequence(children) => {
                let mut result = Vec::new();
                for child in children {
                    let child = child.specialize(facts);
                    if matches!(child, Self::Empty) {
                        continue;
                    }
                    let last = child.always_produces();
                    result.push(child);
                    if last {
                        break;
                    }
                }
                match result.len() {
                    0 => Self::Empty,
                    1 => result.pop().unwrap(),
                    _ => Self::Sequence(result),
                }
            }
        }
    }
    /// This rule as `compile` makes it for a chunk with `possible` biomes
    /// (a copy without them): the biome conditions they decide are constant,
    /// and folded away as `compile` folds them.
    fn fold_biomes(&self, possible: Option<&PossibleBiomes>) -> Self {
        match self {
            Self::Empty => Self::Empty,
            Self::Block(block) => Self::Block(*block),
            Self::Bandlands => Self::Bandlands,
            Self::OreVein {
                blocks,
                raw_ore_chance,
                densities,
                random,
                positive_y,
                two_d,
            } => Self::OreVein {
                blocks: *blocks,
                raw_ore_chance: *raw_ore_chance,
                densities: *densities,
                random: random.clone(),
                positive_y: *positive_y,
                two_d: *two_d,
            },
            Self::Condition { condition, rule } => {
                let condition = match possible {
                    Some(possible) => condition.fold_biomes(possible),
                    None => condition.clone(),
                };
                let rule = rule.fold_biomes(possible);
                match condition.constant_result() {
                    Some(false) => Self::Empty,
                    Some(true) => rule,
                    None => Self::Condition {
                        condition,
                        rule: Box::new(rule),
                    },
                }
            }
            Self::Sequence(children) => {
                let mut result: Vec<_> = children
                    .iter()
                    .map(|child| child.fold_biomes(possible))
                    .filter(|child| !matches!(child, Self::Empty))
                    .collect();
                match result.len() {
                    0 => Self::Empty,
                    1 => result.pop().unwrap(),
                    _ => Self::Sequence(result),
                }
            }
        }
    }
    /// `Some` when applying this rule gives `block` at every position where
    /// none of its ore veins places one: the rule is that block alone, or ore
    /// veins and then it. Each vein begins with its first density, and a
    /// density that is not positive returns `None` before any random is drawn
    /// or another density is read, so a position every vein misses there gives
    /// exactly `block`. One vertical gradient may stand among the veins: it
    /// draws from its own random, so at those positions its block is given
    /// where it holds, wherever it stands.
    fn fill(&self) -> Option<SurfaceFill> {
        let (block, children) = match self {
            Self::Block(block) => (*block, &[][..]),
            Self::Sequence(children) => {
                let (last, children) = children.split_last()?;
                match last {
                    Self::Block(block) => (*block, children),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let mut fill = SurfaceFill {
            block,
            veins: [0; SurfaceFill::MAX_VEINS],
            vein_count: 0,
            gradient: None,
        };
        for (index, child) in children.iter().enumerate() {
            match child {
                Self::OreVein { densities, .. } => {
                    *fill.veins.get_mut(fill.vein_count)? = densities[0];
                    fill.vein_count += 1;
                }
                Self::Condition { condition, rule }
                    if fill.gradient.is_none()
                        && matches!(condition.kind, Kind::Gradient { .. }) =>
                {
                    let Self::Block(block) = **rule else {
                        return None;
                    };
                    fill.gradient = Some((index, block));
                }
                _ => return None,
            }
        }
        Some(fill)
    }
    /// Whether applying this rule never gives `None` (only an error).
    fn always_produces(&self) -> bool {
        match self {
            Self::Block(_) | Self::Bandlands => true,
            Self::Sequence(children) => children.iter().any(Self::always_produces),
            Self::Empty | Self::OreVein { .. } | Self::Condition { .. } => false,
        }
    }
}
impl MaterialRule {
    /// The highest y at which an ore vein of this rule can place a block
    /// (`MaterialRule::OreVein::positive_y`), `i32::MIN` without veins.
    pub fn ore_vein_top(&self) -> i32 {
        let mut top = i32::MIN;
        let all = self.visit_ore_veins(0, &mut 0, &mut |_, [low, high]| {
            if low <= high {
                top = top.max(high);
            }
        });
        if all { top } else { i32::MAX }
    }
    /// The rows of `volume` from the lowest to the highest in which an ore vein
    /// of this rule can place a block (`SamplerContext::positive_rows`).
    pub(crate) fn ore_vein_rows(
        &self,
        context: &mut SamplerContext,
        volume: DensityVolume,
    ) -> Range<usize> {
        let mut rows = 0..0;
        let all = self.visit_ore_veins(0, &mut 0, &mut |density, _| {
            let found = context.positive_rows(&**density, volume);
            if rows.is_empty() {
                rows = found;
            } else if !found.is_empty() {
                rows = rows.start.min(found.start)..rows.end.max(found.end);
            }
        });
        if all { rows } else { 0..volume.sizes()[1] }
    }
    /// Shows `visit` every ore vein's density and `positive_y`. False for a rule
    /// too large to compile (`CompiledRule::compile`), whose veins stay unknown.
    fn visit_ore_veins(
        &self,
        depth: usize,
        nodes: &mut usize,
        visit: &mut dyn FnMut(&Arc<dyn DensitySampler>, [i32; 2]),
    ) -> bool {
        *nodes += 1;
        if depth >= 256 || *nodes > 65536 {
            return false;
        }
        match self {
            Self::Block(_) | Self::Bandlands => true,
            Self::Reference(rule) => rule.visit_ore_veins(depth + 1, nodes, visit),
            Self::OreVein {
                density,
                positive_y,
                ..
            } => {
                visit(density, *positive_y);
                true
            }
            Self::Sequence(children) => {
                (children.iter()).all(|child| child.visit_ore_veins(depth + 1, nodes, visit))
            }
            Self::Condition { then_run, .. } => then_run.visit_ore_veins(depth + 1, nodes, visit),
        }
    }
}
/// A rule specialised (`CompiledRule::specialize`) for each band of y between
/// its vertical gradients' bounds and its ore veins' `positive_y` bounds, and
/// below and at or above the preliminary surface when the rule asks for it:
/// most blocks of a column, deep stone, then evaluate only the few rules that
/// can apply there. Above the preliminary surface each band has one more
/// variant for blocks deeper into their solid run than every floor `StoneDepth`
/// condition reaches. A variant that still asks for the block's biome has one
/// more for each biome met (`MaterialSurfaceQueries::biome_run`), without those
/// questions. Each variant is made when first asked for.
pub struct SurfaceVariants {
    /// The rule the variants specialise.
    base: usize,
    /// The first y of each band after the first, ascending.
    starts: Box<[i32]>,
    /// The band of each y from the first of `starts` to the last, or empty
    /// when those are too far apart.
    bands: Box<[u16]>,
    /// Per band (two per band, below then above the surface, when
    /// `surface`): the variant once made. With `floors`, one more per band
    /// follows, below all of them. The last is `base` itself.
    rules: Box<[Option<Variant>]>,
    /// For each biome met: `rules` where every block has that biome,
    /// `Some(None)` when that gives no block.
    biomes: Vec<(u32, Box<[Option<Option<BandRule>>]>)>,
    /// The rule's floor `StoneDepth` ranges, those that read the secondary
    /// surface noise last.
    floors: Box<[DepthRange]>,
    /// The run fills the variants' `BandRule::Fill` refer to.
    fills: Vec<SurfaceFill>,
    /// Retained budget units across `base` and every materialized band variant
    /// (AST nodes plus owned biome-mask / biome-name storage).
    retained_units: usize,
    pub surface: bool,
}
/// One of a `SurfaceVariants`' rules.
#[derive(Clone, Copy)]
struct Variant {
    /// `None` when it gives no block.
    rule: Option<BandRule>,
    /// `CompiledRule::asks_biome`.
    asks_biome: bool,
}
/// One band's specialised rule, as `build_surface_shared` applies it.
#[derive(Clone, Copy, Debug)]
pub enum BandRule {
    /// Apply this rule at each position.
    Rule(usize),
    /// Apply this rule at each position, except that a whole run of blocks it
    /// gives one block wherever none of its ore veins places one may be
    /// written at once (`MaterialConditions::veins_miss`).
    Fill(usize, usize),
}
impl BandRule {
    /// The rule to apply at one position.
    pub fn rule(self) -> usize {
        match self {
            Self::Rule(rule) | Self::Fill(rule, _) => rule,
        }
    }
}
/// A rule that gives one block wherever none of its ore veins places one, and
/// the veins that can stop it: `BandRule::Fill`'s run fill, tested through
/// `MaterialConditions::veins_miss`. A gradient may mix a second block in.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceFill {
    /// The block of every position no vein places one at.
    pub block: BlockStateId,
    /// The veins' first density bindings, in application order.
    pub veins: [usize; Self::MAX_VEINS],
    pub vein_count: usize,
    /// The place of a vertical gradient in the rule, and the block it gives
    /// where it holds instead of `block` (`MaterialConditions::gradient_runs`).
    pub gradient: Option<(usize, BlockStateId)>,
}
impl SurfaceFill {
    /// Most veins one run fill tests.
    pub const MAX_VEINS: usize = 4;
    /// The veins' density bindings.
    #[inline]
    pub fn veins(&self) -> &[usize] {
        &self.veins[..self.vein_count]
    }
}
impl SurfaceVariants {
    /// Most blocks `bands` covers: any dimension's height.
    const MAX_BANDS_HEIGHT: usize = 4096;
    /// `bands` for `starts`.
    fn band_table(starts: &[i32]) -> Box<[u16]> {
        let [first, .., last] = *starts else {
            return Box::default();
        };
        if last.abs_diff(first) as usize >= Self::MAX_BANDS_HEIGHT {
            return Box::default();
        }
        (first..=last)
            .map(|y| starts.partition_point(|&start| start <= y) as u16)
            .collect()
    }
    fn from_rule<R: RandomSource>(base: usize, rule: &CompiledRule<R>) -> Self {
        let (mut starts, mut surface, mut floors) = (Vec::new(), false, Vec::new());
        rule.inputs(&mut starts, &mut surface, &mut floors);
        starts.sort_unstable();
        starts.dedup();
        floors.sort_by_key(|range| range.secondary_depth_range != 0);
        let starts = starts.into_boxed_slice();
        let sides = if surface { 2 } else { 1 } + usize::from(!floors.is_empty());
        let mut rules = vec![None; (starts.len() + 1) * sides];
        rules.push(Some(Variant {
            rule: Some(BandRule::Rule(base)),
            asks_biome: rule.asks_biome(),
        }));
        Self {
            base,
            rules: rules.into_boxed_slice(),
            biomes: Vec::new(),
            floors: floors.into_boxed_slice(),
            fills: Vec::new(),
            bands: Self::band_table(&starts),
            starts,
            retained_units: rule.retained_cost(),
            surface,
        }
    }
    /// Retained cache budget units across `base`, every materialized band
    /// variant (including owned biome-mask / biome-name storage), band tables,
    /// and the `key_words`-word `possible_ids` cache key.
    fn retained_cost(&self, key_words: usize) -> usize {
        self.retained_units
            .saturating_add(self.starts.len())
            .saturating_add(self.bands.len() / 4)
            .saturating_add(self.rules.len() * (1 + self.biomes.len()))
            .saturating_add(self.floors.len())
            .saturating_add(self.fills.len())
            .saturating_add(key_words)
    }
    /// The band holding `y`.
    #[inline]
    pub fn band(&self, y: i32) -> usize {
        let from_first = self
            .starts
            .first()
            .map(|&first| y.wrapping_sub(first) as usize);
        match from_first.and_then(|offset| self.bands.get(offset)) {
            Some(&band) => usize::from(band),
            None => self.starts.partition_point(|&start| start <= y),
        }
    }
    /// The run fill `BandRule::Fill` index refers to.
    pub fn fill(&self, index: usize) -> &SurfaceFill {
        &self.fills[index]
    }
    /// The inclusive y bounds of `band`.
    pub fn band_bounds(&self, band: usize) -> [i32; 2] {
        let low = if band == 0 {
            i32::MIN
        } else {
            self.starts[band - 1]
        };
        let high = self.starts.get(band).map_or(i32::MAX, |&next| next - 1);
        [low, high]
    }
}
impl<R: RandomSource, S: MaterialSurfaceQueries> MaterialConditions<R, S>
where
    R::Positional: Clone,
{
    /// The bands of the specialised variants of rule `index`
    /// (`SurfaceVariants`); `surface_variant` makes each.
    pub fn surface_variants(&mut self, index: usize) -> Result<SurfaceVariants, MaterialRuleError> {
        let rule = self
            .rules
            .get(index)
            .ok_or(MaterialRuleError::UnknownRule)?;
        Ok(SurfaceVariants::from_rule(index, rule))
    }
    /// The variant for `band`, `above` the preliminary surface (ignored unless
    /// `variants.surface`), or `None` when it gives no block at any position
    /// of the band.
    #[inline]
    pub fn surface_variant(
        &mut self,
        variants: &mut SurfaceVariants,
        band: usize,
        above: bool,
    ) -> Option<BandRule> {
        self.band_variant(variants, band, above, false).1.rule
    }
    /// `surface_variant`, or with `below_floors` the band's variant below every
    /// floor range (`Self::below_floors`), and its slot in `variants.rules`.
    #[inline]
    fn band_variant(
        &mut self,
        variants: &mut SurfaceVariants,
        band: usize,
        above: bool,
        below_floors: bool,
    ) -> (usize, Variant) {
        let slot = if below_floors {
            let sides = if variants.surface { 2 } else { 1 };
            (variants.starts.len() + 1) * sides + band
        } else if variants.surface {
            band * 2 + usize::from(above)
        } else {
            band
        };
        let variant = match variants.rules[slot] {
            Some(variant) => variant,
            None => self.make_surface_variant(variants, band, above, below_floors, slot),
        };
        (slot, variant)
    }
    /// `rule`, the variant of `slot`, where every block has `biome`.
    fn biome_variant(
        &mut self,
        variants: &mut SurfaceVariants,
        slot: usize,
        rule: BandRule,
        biome: u32,
    ) -> Option<BandRule> {
        let known = variants.biomes.iter().position(|(id, _)| *id == biome);
        let known = known.unwrap_or_else(|| {
            let rules = vec![None; variants.rules.len()].into_boxed_slice();
            variants.biomes.push((biome, rules));
            variants.biomes.len() - 1
        });
        if let Some(rule) = variants.biomes[known].1[slot] {
            return rule;
        }
        let rule = self.rules[rule.rule()].specialize(Facts {
            low: i32::MIN,
            high: i32::MAX,
            above_surface: None,
            below_floors: false,
            biome: Some(biome),
        });
        let rule = self.keep_variant(variants, rule);
        variants.biomes[known].1[slot] = Some(rule);
        rule
    }
    /// Whether the rule has floor `StoneDepth` conditions and none of them
    /// holds `stone_above` blocks into a solid run of the current column. Then
    /// none holds further down the run either.
    pub(crate) fn below_floors(&mut self, variants: &SurfaceVariants, stone_above: i32) -> bool {
        !variants.floors.is_empty()
            && variants
                .floors
                .iter()
                .all(|range| stone_above > range.limit(&mut self.context))
    }
    #[cold]
    fn make_surface_variant(
        &mut self,
        variants: &mut SurfaceVariants,
        band: usize,
        above: bool,
        below_floors: bool,
        slot: usize,
    ) -> Variant {
        let [low, high] = variants.band_bounds(band);
        let facts = Facts {
            low,
            high,
            above_surface: variants.surface.then_some(above),
            below_floors,
            biome: None,
        };
        let rule = self.rules[variants.base].specialize(facts);
        let variant = Variant {
            asks_biome: rule.asks_biome(),
            rule: self.keep_variant(variants, rule),
        };
        variants.rules[slot] = Some(variant);
        variant
    }
    /// Adds a variant's rule to this worker's, unless it gives no block.
    fn keep_variant(
        &mut self,
        variants: &mut SurfaceVariants,
        rule: CompiledRule<R>,
    ) -> Option<BandRule> {
        if matches!(rule, CompiledRule::Empty) {
            return None;
        }
        variants.retained_units = variants.retained_units.saturating_add(rule.retained_cost());
        let index = self.rules.len();
        let fill = rule.fill().map(|fill| {
            variants.fills.push(fill);
            variants.fills.len() - 1
        });
        self.rules.push(rule);
        Some(match fill {
            Some(fill) => BandRule::Fill(index, fill),
            None => BandRule::Rule(index),
        })
    }
    /// A descending column can use this rule down to the returned inclusive
    /// Y. Keep the general rule until it actually asks for the preliminary
    /// surface: unreachable branches must not cause a new sampler call.
    /// `below_floors` must hold (`Self::below_floors`) for every block the
    /// rule is then applied to, with the depth it is applied with.
    pub(crate) fn descending_band(
        &mut self,
        variants: &mut SurfaceVariants,
        y: i32,
        below_floors: bool,
    ) -> (i32, Option<BandRule>) {
        let (low, slot, variant) =
            if variants.surface && self.context.minimum_revision != self.context.column_revision {
                let base = variants.rules.len() - 1;
                (y, base, variants.rules[base].expect("made with the bands"))
            } else {
                let band = variants.band(y);
                let mut low = variants.band_bounds(band)[0];
                let above = variants.surface && y >= self.context.minimum;
                if above {
                    low = low.max(self.context.minimum);
                }
                let below_floors = below_floors && (above || !variants.surface);
                let (slot, variant) = self.band_variant(variants, band, above, below_floors);
                (low, slot, variant)
            };
        if let (Some(rule), true) = (variant.rule, variant.asks_biome) {
            let position = BlockPos::new(self.context.position.x, y, self.context.position.z);
            if let Some((biome, from)) = self.context.surface.biome_run(position) {
                let rule = self.biome_variant(variants, slot, rule, biome);
                return (low.max(from), rule);
            }
        }
        (low, variant.rule)
    }
    /// The blocks a fill of `rule` with a gradient gives the `len` blocks from
    /// `top` down, where every vein misses: each run's top y, length and block.
    pub(crate) fn gradient_runs<E>(
        &self,
        rule: usize,
        fill: &SurfaceFill,
        top: BlockPos,
        len: i32,
        mut write: impl FnMut(i32, i32, BlockStateId) -> Result<(), E>,
    ) -> Result<(), E> {
        let Some((index, block)) = fill.gradient else {
            return write(top.y, len, fill.block);
        };
        let (low, high, random) = match &self.rules[rule] {
            CompiledRule::Sequence(children) => match &children[index] {
                CompiledRule::Condition { condition, .. } => match &condition.kind {
                    Kind::Gradient { low, high, random } => (*low, *high, random),
                    _ => unreachable!("`CompiledRule::fill` found a gradient there"),
                },
                _ => unreachable!("`CompiledRule::fill` found a condition there"),
            },
            _ => unreachable!("a fill with a gradient is a sequence"),
        };
        let block_at = |y| {
            if gradient_holds(low, high, random, BlockPos::new(top.x, y, top.z)) {
                block
            } else {
                fill.block
            }
        };
        let (mut start, mut state) = (top.y, block_at(top.y));
        for y in (top.y - len + 1..top.y).rev() {
            let next = block_at(y);
            if next != state {
                write(start, start - y, state)?;
                (start, state) = (y, next);
            }
        }
        write(start, start - (top.y - len), state)
    }
    /// Whether every ore vein of `fill` places nothing at `position`: each
    /// begins with a density test, and a density that is not positive returns
    /// `None` before any random is drawn or another density is read.
    pub fn veins_miss(
        &mut self,
        fill: &SurfaceFill,
        position: BlockPos,
    ) -> Result<bool, MaterialRuleError> {
        for &index in fill.veins() {
            if self
                .context
                .surface
                .density(index, position, self.context.block_revision)?
                > 0.0
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
/// Cached biome-folded rule tree and its lazily populated `SurfaceVariants`,
/// keyed by the trimmed possible-biome bitset of a chunk's 3x3 region.
struct CachedVariantSet<R: RandomSource> {
    possible_ids: Box<[u64]>,
    rules: Vec<CompiledRule<R>>,
    variants: SurfaceVariants,
}

const VARIANT_CACHE_LIMIT: usize = 16;
/// Maximum retained budget units per `CachedVariantSet`, charging rule and
/// condition AST nodes, owned biome-mask `u64` words (and biome-name storage)
/// across `base` and every materialized variant, band tables, and the
/// `possible_ids` cache key words. Entries that grow past this budget still
/// build band variants on demand for the active chunk (leaving generated
/// blocks unchanged) but are dropped when the chunk finishes instead of
/// remaining cached on the worker.
const VARIANT_ENTRY_BUDGET: usize = 4096;

fn trim_words(words: &[u64]) -> &[u64] {
    let mut len = words.len();
    while len > 0 && words[len - 1] == 0 {
        len -= 1;
    }
    &words[..len]
}

/// A world's surface rule compiled once for every chunk of a generator
/// worker: the rule before any chunk's possible biomes fold it, the noises it
/// bound, and the densities (ore veins) it binds to each chunk's volume, in
/// the order it bound them.
pub struct CompiledSurfaceRule<R: RandomSource> {
    generation: super::WorldGenerationContext,
    rule: CompiledRule<R>,
    noises: Vec<((Arc<str>, bool), Arc<dyn Noise>)>,
    densities: Vec<DensityBinding>,
    /// Monotonic revision watermark across chunks reusing cached variant trees,
    /// ensuring cached `Compiled` condition nodes never match a prior chunk's revision.
    next_revision: i64,
    cached: Vec<CachedVariantSet<R>>,
}
impl<R: RandomSource> CompiledSurfaceRule<R> {
    /// Whether binding this compiled rule to a worker samples any density
    /// eagerly.
    pub(crate) fn has_eager_density_bindings(&self) -> bool {
        self.densities.iter().any(|(_, eager, _)| *eager)
    }
}
/// A density a rule binds: its root, whether it is sampled over the volume,
/// and whether it ignores Y.
type DensityBinding = (Arc<dyn DensitySampler>, bool, bool);
/// The densities `CompiledRule::compile` binds for `rule`, in its order,
/// with whether it samples each over the volume and whether it ignores Y.
fn density_bindings(rule: &MaterialRule, out: &mut Vec<DensityBinding>) {
    match rule {
        MaterialRule::Reference(value) => density_bindings(value, out),
        MaterialRule::OreVein {
            density,
            richness,
            filler_gap,
            two_d,
            ..
        } => out.extend([
            (Arc::clone(density), true, two_d[0]),
            (Arc::clone(richness), true, two_d[1]),
            (Arc::clone(filler_gap), false, two_d[2]),
        ]),
        MaterialRule::Condition { then_run, .. } => density_bindings(then_run, out),
        MaterialRule::Sequence(children) => {
            for child in children {
                density_bindings(child, out);
            }
        }
        MaterialRule::Block(_) | MaterialRule::Bandlands => {}
    }
}
impl<R: RandomSource, S: MaterialSurfaceQueries> MaterialConditions<R, S>
where
    R::Positional: Clone,
{
    fn build_surface_variants(&self, index: usize) -> SurfaceVariants {
        SurfaceVariants::from_rule(index, &self.rules[index])
    }

    fn compile_shared_entry(
        &mut self,
        rule: &MaterialRule,
    ) -> Result<CompiledSurfaceRule<R>, DecodeError> {
        let possible = self.context.possible_biomes.take();
        let prev_fold = self.context.fold_possible;
        self.context.fold_possible = false;
        let compiled =
            CompiledRule::compile(rule.clone(), &self.root, &mut self.context, 0, &mut 0);
        self.context.fold_possible = prev_fold;
        self.context.possible_biomes = possible;
        let compiled = compiled?;
        let noises = self
            .context
            .noises
            .iter()
            .map(|cached| {
                (
                    (Arc::clone(&cached.name), cached.is_3d),
                    Arc::clone(&cached.sampler),
                )
            })
            .collect();
        let mut densities = Vec::new();
        density_bindings(rule, &mut densities);
        Ok(CompiledSurfaceRule {
            generation: self.context.generation,
            rule: compiled,
            noises,
            densities,
            next_revision: 0,
            cached: Vec::new(),
        })
    }

    fn bind_shared_resources(
        &mut self,
        cached: &CompiledSurfaceRule<R>,
    ) -> Result<(), DecodeError> {
        for ((name, is_3d), sampler) in &cached.noises {
            self.context.noises.push(CachedNoise {
                name: Arc::clone(name),
                sampler: Arc::clone(sampler),
                is_3d: *is_3d,
                revision: if *is_3d {
                    self.context.block_revision
                } else {
                    self.context.column_revision
                }
                .wrapping_sub(1),
                value: 0.0,
            });
        }
        self.context.noises_indexed = false;
        for (sampler, eager, two_d) in &cached.densities {
            let revision = if *two_d {
                self.context.column_revision
            } else {
                self.context.block_revision
            };
            self.context.surface.bind_density_rows(
                Arc::clone(sampler),
                *eager,
                *two_d,
                revision,
            )?;
        }
        Ok(())
    }

    /// Resolve possible biomes into a trimmed borrowed-or-owned bitset when the
    /// surface numbers biomes (borrowing `possible_biome_ids` directly, or
    /// converting `possible_biomes` via `biome_index`). Returns `Err(())` if
    /// `possible_biomes` contains a biome the surface does not number.
    fn resolve_possible_ids(&self) -> Result<Option<Cow<'_, [u64]>>, ()> {
        if !self.context.fold_possible {
            return Ok(None);
        }
        if let Some(ids) = self.context.surface.possible_biome_ids() {
            return Ok(Some(Cow::Borrowed(trim_words(ids))));
        }
        let Some(names) = &self.context.possible_biomes else {
            return Ok(None);
        };
        let mut ids = Vec::new();
        for name in names {
            let Some(Some(id)) = self.context.surface.biome_index(name) else {
                return Err(());
            };
            let word = id as usize / 64;
            if ids.len() <= word {
                ids.resize(word + 1, 0);
            }
            ids[word] |= 1 << (id % 64);
        }
        while ids.last() == Some(&0) {
            ids.pop();
        }
        Ok(Some(Cow::Owned(ids)))
    }

    /// `add_rule`, compiling `rule` only the first time `shared` is used:
    /// later workers take the compiled rule and its noises, bind its densities
    /// to their own volume in the same order, and fold it with their own
    /// possible biomes as `compile` does. A worker that already holds rules or
    /// noises, or a possible biome the surface doesn't number, compiles as
    /// `add_rule` does.
    pub fn add_shared_rule(
        &mut self,
        rule: &MaterialRule,
        shared: &mut Option<CompiledSurfaceRule<R>>,
    ) -> Result<usize, DecodeError> {
        let fresh = self.rules.is_empty() && self.context.noises.is_empty();
        if !fresh || self.rules.len() >= 8192 {
            return self.add_rule(rule.clone());
        }
        // Only materialize an owned bitset when converting `possible_biomes`;
        // a surface's borrowed `possible_biome_ids()` slice is re-borrowed below
        // after binding shared resources without allocating.
        let owned_ids =
            if !self.context.fold_possible || self.context.surface.possible_biome_ids().is_some() {
                None
            } else {
                match self.resolve_possible_ids() {
                    Ok(Some(Cow::Owned(ids))) => Some(ids),
                    Ok(Some(Cow::Borrowed(_))) | Ok(None) => None,
                    Err(()) => return self.add_rule(rule.clone()),
                }
            };
        if let Some(cached) = shared.as_ref()
            && cached.generation == self.context.generation
        {
            self.bind_shared_resources(cached)?;
        } else {
            *shared = Some(self.compile_shared_entry(rule)?);
        }
        let shared = shared.as_ref().expect("compiled above");
        let ids: Option<Cow<'_, [u64]>> = if !self.context.fold_possible {
            None
        } else {
            match owned_ids {
                Some(ids) => Some(Cow::Owned(ids)),
                None => self
                    .context
                    .surface
                    .possible_biome_ids()
                    .map(|ids| Cow::Borrowed(trim_words(ids))),
            }
        };
        let possible = ids.as_deref().map(|ids| PossibleBiomes {
            names: self.context.possible_biomes.as_ref(),
            ids,
        });
        let folded = shared.rule.fold_biomes(possible.as_ref());
        let index = self.rules.len();
        self.rules.push(folded);
        Ok(index)
    }

    /// Prepare a chunk's folded surface rule and cached `SurfaceVariants`,
    /// reusing a previously folded + band-specialized tree when a chunk's 3x3
    /// neighborhood has the same possible-biome bitset. Must be paired with
    /// [`Self::finish_shared_surface`].
    pub(crate) fn prepare_shared_surface(
        &mut self,
        rule: &MaterialRule,
        shared: &mut Option<CompiledSurfaceRule<R>>,
    ) -> Result<(SurfaceVariants, Option<Box<[u64]>>), DecodeError> {
        let fresh = self.rules.is_empty() && self.context.noises.is_empty();
        if !fresh || self.rules.len() >= 8192 {
            let id = self.add_rule(rule.clone())?;
            let variants = self.build_surface_variants(id);
            return Ok((variants, None));
        }
        if !self.context.fold_possible {
            let id = self.add_shared_rule(rule, shared)?;
            let variants = self.build_surface_variants(id);
            return Ok((variants, None));
        }
        let owned_ids = if self.context.surface.possible_biome_ids().is_some() {
            None
        } else {
            match self.resolve_possible_ids() {
                Ok(Some(Cow::Owned(ids))) => Some(ids),
                Ok(Some(Cow::Borrowed(_))) => None,
                Ok(None) | Err(()) => {
                    let id = self.add_shared_rule(rule, shared)?;
                    let variants = self.build_surface_variants(id);
                    return Ok((variants, None));
                }
            }
        };
        if shared
            .as_ref()
            .is_none_or(|cached| cached.generation != self.context.generation)
        {
            *shared = Some(self.compile_shared_entry(rule)?);
        } else {
            let cached = shared.as_mut().expect("checked above");
            if cached.next_revision > i64::MAX - (1 << 30) {
                cached.cached.clear();
                cached.next_revision = 0;
            }
            let base = cached.next_revision;
            self.context.column_revision = base;
            self.context.block_revision = base;
            self.context.secondary_revision = base.wrapping_sub(1);
            self.context.minimum_revision = base.wrapping_sub(1);
            self.bind_shared_resources(cached)?;
        }
        let cached = shared.as_mut().expect("compiled above");
        let ids: Cow<'_, [u64]> = match owned_ids {
            Some(ids) => Cow::Owned(ids),
            None => Cow::Borrowed(trim_words(
                self.context
                    .surface
                    .possible_biome_ids()
                    .expect("checked above"),
            )),
        };
        if let Some(pos) = cached
            .cached
            .iter()
            .position(|entry| entry.possible_ids.as_ref() == ids.as_ref())
        {
            let entry = cached.cached.remove(pos);
            self.rules = entry.rules;
            return Ok((entry.variants, Some(entry.possible_ids)));
        }
        let possible = PossibleBiomes {
            names: self.context.possible_biomes.as_ref(),
            ids: ids.as_ref(),
        };
        let folded = cached.rule.fold_biomes(Some(&possible));
        let variants = SurfaceVariants::from_rule(0, &folded);
        let cached_slot =
            (variants.retained_cost(ids.len()) <= VARIANT_ENTRY_BUDGET).then(|| match ids {
                Cow::Owned(vec) => vec.into_boxed_slice(),
                Cow::Borrowed(slice) => slice.into(),
            });
        self.rules.push(folded);
        Ok((variants, cached_slot))
    }

    /// Return the chunk's folded rule + specialized `SurfaceVariants` to `shared`
    /// and advance the revision watermark past all revisions used by this chunk.
    /// Entries whose accumulated specialized variants and cache key exceed
    /// [`VARIANT_ENTRY_BUDGET`] are dropped instead of persisting across chunks.
    pub(crate) fn finish_shared_surface(
        &mut self,
        shared: &mut Option<CompiledSurfaceRule<R>>,
        variants: SurfaceVariants,
        cached_slot: Option<Box<[u64]>>,
    ) {
        let Some(cached) = shared.as_mut() else {
            return;
        };
        let used_max = self
            .context
            .column_revision
            .max(self.context.block_revision);
        cached.next_revision = cached.next_revision.max(used_max.wrapping_add(2));
        if let Some(possible_ids) = cached_slot
            && variants.retained_cost(possible_ids.len()) <= VARIANT_ENTRY_BUDGET
        {
            if cached.cached.len() >= VARIANT_CACHE_LIMIT {
                cached.cached.remove(0);
            }
            cached.cached.push(CachedVariantSet {
                possible_ids,
                rules: std::mem::take(&mut self.rules),
                variants,
            });
        }
    }
}
impl<R: RandomSource, T: MaterialSurfaceQueries> MaterialConditions<R, MaterialDensitySources<T>> {
    /// The shared sampler context the density bindings sample through, for
    /// callers that interleave aquifer queries with rule evaluation.
    pub fn sampler_context_mut(&mut self) -> &mut SamplerContext {
        self.context.surface.sampler_context_mut()
    }
    /// Re-target the per-cell density bindings for a reused worker.
    pub fn retarget_surface_densities(&mut self, position: [i32; 3]) -> Result<(), DecodeError> {
        self.context.surface.retarget(position)
    }
}
impl<R: RandomSource, S: MaterialSurfaceQueries> MaterialConditions<R, S> {
    /// Compile all children in order, even after an unconditional block rule.
    /// Failed compilation never adds a partial rule to this worker.
    pub fn add_rule(&mut self, rule: MaterialRule) -> Result<usize, DecodeError> {
        if self.rules.len() >= 8192 {
            return Err(DecodeError::Field("material rule count"));
        }
        let compiled = CompiledRule::compile(rule, &self.root, &mut self.context, 0, &mut 0)?;
        let index = self.rules.len();
        self.rules.push(compiled);
        Ok(index)
    }
    /// Predicates read the worker's updated context. Position arguments are
    /// forwarded to block-producing rules independently, as in vanilla.
    pub fn try_apply(
        &mut self,
        index: usize,
        position: BlockPos,
    ) -> Result<Option<BlockStateId>, MaterialRuleError> {
        self.rules
            .get_mut(index)
            .ok_or(MaterialRuleError::UnknownRule)?
            .apply(position, &mut self.context)
    }
}

#[cfg(test)]
mod tests;
