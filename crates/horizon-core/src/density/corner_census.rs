//! Who computes the terrain's interpolation corners, for measuring only (feature `corner-census`,
//! which a heap-census build turns on, and tests). Chunks side by side share the corner columns of
//! the edge between them, and each computes them. This counts, for each interpolated function, the
//! corner values computed in [`SamplerContext::sample_terrain`] and those a neighbour had finished
//! or was computing at that moment. It only watches: no value is kept or changed.
use super::*;
use crate::fast_hash::FxHashMap;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Whether this build counts corners.
pub const ON: bool = cfg!(any(test, feature = "corner-census"));

/// How many (function, chunk) pairs are remembered: with the overworld's five interpolations
/// about 3,200 chunks, 20 rows of a pregeneration strip 151 chunks wide.
const REMEMBERED: usize = 16_384;
const CHUNK: i32 = 16;

static CENSUS: LazyLock<Mutex<Census>> = LazyLock::new(|| Mutex::new(Census::new(REMEMBERED)));

thread_local! {
    static TERRAIN: Cell<Option<Terrain>> = const { Cell::new(None) };
}

/// The terrain volume this thread is sampling.
#[derive(Clone, Copy)]
struct Terrain {
    /// The graph compiler whose functions it sampled: one for each level.
    level: Option<u64>,
}

/// One interpolated function: its compiler and its id there.
type Function = (u64, usize);
/// A function over the chunk at (x, z).
type Patch = (Function, [i32; 2]);

#[derive(Clone, Copy)]
enum State {
    Running,
    /// Finished when this many terrain volumes were.
    Done(u64),
}

#[derive(Clone, Copy, Default)]
struct Counts {
    cell: [i32; 3],
    /// The corner values of a whole chunk.
    whole: u64,
    chunks: u64,
    computed: u64,
    finished: u64,
    running: u64,
    /// Computed for a chunk that had them computed before.
    again: u64,
    time: Duration,
}

struct Census {
    capacity: usize,
    functions: FxHashMap<Function, Counts>,
    patches: FxHashMap<Patch, State>,
    /// The patches by age, oldest first.
    order: VecDeque<Patch>,
    forgotten: u64,
    /// Terrain volumes sampled, in all and for each level.
    terrains: u64,
    levels: FxHashMap<u64, u64>,
    /// Finished corner values by how many terrain volumes ago the neighbour finished them: slot
    /// `i` holds those below `1 << i`.
    ages: [u64; 16],
    terrain_time: Duration,
    steps: u64,
    step_time: Duration,
}

impl Census {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            functions: FxHashMap::default(),
            patches: FxHashMap::default(),
            order: VecDeque::new(),
            forgotten: 0,
            terrains: 0,
            levels: FxHashMap::default(),
            ages: [0; 16],
            terrain_time: Duration::ZERO,
            steps: 0,
            step_time: Duration::ZERO,
        }
    }

    /// `function` starts computing `corners`. Returns the patch to [`Self::finish`]; none when
    /// the corners are not a whole chunk's or `alone` says they are this chunk's only.
    fn start(&mut self, function: Function, corners: DensityVolume, alone: bool) -> Option<Patch> {
        let sizes = corners.sizes();
        let counts = self.functions.entry(function).or_default();
        counts.cell = corners.steps();
        counts.chunks += 1;
        counts.computed += corners.size() as u64;
        let chunk = whole_chunk(corners)?;
        counts.whole = corners.size() as u64;
        if alone {
            return None;
        }
        let (mut finished, mut running) = (0, 0);
        for x in 0..sizes[0] {
            for z in 0..sizes[2] {
                match self.neighbour(function, chunk, [side(x, sizes[0]), side(z, sizes[2])]) {
                    Some(State::Done(at)) => {
                        finished += sizes[1] as u64;
                        let age = self.terrains - at;
                        let slot = (u64::BITS - age.leading_zeros()) as usize;
                        self.ages[slot.min(self.ages.len() - 1)] += sizes[1] as u64;
                    }
                    Some(State::Running) => running += sizes[1] as u64,
                    None => {}
                }
            }
        }
        let patch = (function, chunk);
        let known = self.patches.insert(patch, State::Running).is_some();
        let counts = self.functions.entry(function).or_default();
        counts.finished += finished;
        counts.running += running;
        if known {
            counts.again += corners.size() as u64;
        } else {
            self.order.push_back(patch);
            if self.order.len() > self.capacity
                && let Some(oldest) = self.order.pop_front()
            {
                self.patches.remove(&oldest);
                self.forgotten += 1;
            }
        }
        Some(patch)
    }

    /// The best state among the chunks that share a corner column on `sides` of `chunk`: the one
    /// finished last, else one that is running.
    fn neighbour(&self, function: Function, chunk: [i32; 2], sides: [i32; 2]) -> Option<State> {
        let mut best = None;
        for [dx, dz] in [[sides[0], 0], [0, sides[1]], sides] {
            if [dx, dz] == [0, 0] {
                continue;
            }
            let beside = [chunk[0].wrapping_add(dx), chunk[1].wrapping_add(dz)];
            best = match (best, self.patches.get(&(function, beside)).copied()) {
                (Some(State::Done(a)), Some(State::Done(b))) => Some(State::Done(a.max(b))),
                (Some(State::Done(a)), _) => Some(State::Done(a)),
                (best, state) => state.or(best),
            };
        }
        best
    }

    fn finish(&mut self, function: Function, patch: Option<Patch>, time: Duration) {
        self.functions.entry(function).or_default().time += time;
        if let Some(state) = patch.and_then(|patch| self.patches.get_mut(&patch)) {
            *state = State::Done(self.terrains);
        }
    }

    fn report(&self) -> serde_json::Value {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        let mut functions: Vec<_> = self.functions.iter().collect();
        functions.sort_by_key(|(function, _)| **function);
        let functions: Vec<_> = functions
            .into_iter()
            .map(|(&(level, id), counts)| {
                let whole = self.levels.get(&level).copied().unwrap_or(0) * counts.whole;
                serde_json::json!({
                    "function": format!("{level}:{id}"),
                    "cell": counts.cell,
                    "chunks": counts.chunks,
                    "computed": counts.computed,
                    "neighbour_had_finished": counts.finished,
                    "neighbour_was_running": counts.running,
                    "skipped": whole.saturating_sub(counts.computed),
                    "computed_again": counts.again,
                    "wall_ms": ms(counts.time),
                })
            })
            .collect();
        let ages: Vec<_> = (self.ages.iter().enumerate())
            .filter(|(_, corners)| **corners > 0)
            .map(|(slot, corners)| {
                serde_json::json!({"terrains_ago_below": 1_u64 << slot, "corners": corners})
            })
            .collect();
        serde_json::json!({
            "functions": functions,
            "finished_ages": ages,
            "terrains": self.terrains,
            "sample_terrain_wall_ms": ms(self.terrain_time),
            "terrain_steps": self.steps,
            "terrain_step_wall_ms": ms(self.step_time),
            "remembered": self.patches.len(),
            "forgotten": self.forgotten,
        })
    }
}

/// The chunk whose corners `corners` are, both edges included.
fn whole_chunk(corners: DensityVolume) -> Option<[i32; 2]> {
    let (sizes, steps, minimum) = (corners.sizes(), corners.steps(), corners.minimum());
    [0, 2]
        .iter()
        .all(|&axis| {
            minimum[axis].rem_euclid(CHUNK) == 0
                && steps[axis].wrapping_mul(sizes[axis] as i32 - 1) == CHUNK
        })
        .then(|| [minimum[0], minimum[2]].map(|block| block.div_euclid(CHUNK)))
}

/// The side of the chunk corner `index` of `size` lies on: -1, 1, or 0 inside.
fn side(index: usize, size: usize) -> i32 {
    i32::from(index + 1 == size) - i32::from(index == 0)
}

fn census() -> MutexGuard<'static, Census> {
    CENSUS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts what `sample` computes: `function`'s values at `corners`. `alone` when what this chunk
/// is blended with changes them.
pub(super) fn corners<T>(
    function: Option<Function>,
    corners: DensityVolume,
    alone: bool,
    sample: impl FnOnce() -> T,
) -> T {
    if !ON {
        return sample();
    }
    let (Some(function), Some(_)) = (function, TERRAIN.get()) else {
        return sample();
    };
    TERRAIN.set(Some(Terrain {
        level: Some(function.0),
    }));
    let patch = census().start(function, corners, alone);
    let start = Instant::now();
    let result = sample();
    let time = start.elapsed();
    census().finish(function, patch, time);
    result
}

/// Counts the corners `sample` computes as a terrain volume's.
pub(super) fn terrain<T>(sample: impl FnOnce() -> T) -> T {
    if !ON {
        return sample();
    }
    TERRAIN.set(Some(Terrain { level: None }));
    let start = Instant::now();
    let result = sample();
    let time = start.elapsed();
    let level = TERRAIN.take().and_then(|terrain| terrain.level);
    let mut census = census();
    census.terrains += 1;
    census.terrain_time += time;
    if let Some(level) = level {
        *census.levels.entry(level).or_default() += 1;
    }
    result
}

/// Times a chunk's terrain step until dropped; none in a build that does not count.
pub fn step() -> Option<Step> {
    ON.then(|| Step(Instant::now()))
}
pub struct Step(Instant);
impl Drop for Step {
    fn drop(&mut self) {
        let time = self.0.elapsed();
        let mut census = census();
        census.steps += 1;
        census.step_time += time;
    }
}

/// The counts so far; none in a build that does not count.
pub fn report() -> Option<serde_json::Value> {
    ON.then(|| census().report())
}

#[cfg(test)]
mod tests;
