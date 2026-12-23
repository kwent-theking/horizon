//! The game's and the world generator's collision tables as one, where their contents are equal.
use super::CachedCollisionRegistry;
use horizon_core::{
    geometry::{Axis, VoxelShape},
    shared_table::SharedTables,
};
use std::sync::Arc;

static TABLES: SharedTables<CachedCollisionRegistry<'static>> = SharedTables::new();

pub(super) fn share(
    table: CachedCollisionRegistry<'static>,
) -> Arc<CachedCollisionRegistry<'static>> {
    TABLES.share(table, same_table)
}

/// Whether the tables answer every question alike: the same registry, each shape's geometry bit
/// for bit, and which entries are the shared empty and full shapes (every other entry of a table
/// has an identity of its own).
fn same_table(a: &CachedCollisionRegistry<'_>, b: &CachedCollisionRegistry<'_>) -> bool {
    // Every field is named, so a field added to the table is a compile error here until it is
    // compared.
    let CachedCollisionRegistry {
        registry,
        shapes,
        state_shapes,
        grid_count,
        canonical_identities,
        contexts,
        outline_edges,
        scaffolding_collision,
        block_entity_shapes,
    } = a;
    let (empty, block) = (VoxelShape::empty(), VoxelShape::block());
    std::ptr::eq(*registry, b.registry)
        && *state_shapes == b.state_shapes
        && *grid_count == b.grid_count
        && *canonical_identities == b.canonical_identities
        && *contexts == b.contexts
        && *scaffolding_collision == b.scaffolding_collision
        && *block_entity_shapes == b.block_entity_shapes
        && shapes.len() == b.shapes.len()
        && shapes.iter().zip(&b.shapes).all(|(a, b)| {
            a.same_identity(&empty) == b.same_identity(&empty)
                && a.same_identity(&block) == b.same_identity(&block)
                && same_geometry(a, b)
        })
        && outline_edges.len() == b.outline_edges.len()
        && outline_edges.iter().all(|(id, edges)| {
            b.outline_edges
                .get(id)
                .is_some_and(|other| same_bits(edges.as_flattened(), other.as_flattened()))
        })
}

fn same_geometry(a: &VoxelShape, b: &VoxelShape) -> bool {
    let [xs, ys, zs] = a.sizes();
    a.sizes() == b.sizes()
        && a.is_cube() == b.is_cube()
        && a.cube_coordinate_axes() == b.cube_coordinate_axes()
        && a.discrete_bounds() == b.discrete_bounds()
        && Axis::ALL
            .into_iter()
            .all(|axis| same_bits(a.coordinates(axis), b.coordinates(axis)))
        && (0..xs as i32).all(|x| {
            (0..ys as i32).all(|y| (0..zs as i32).all(|z| a.is_full(x, y, z) == b.is_full(x, y, z)))
        })
}

fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{BlockRegistry, BlockStateId};
    use horizon_core::geometry::{Aabb, Vec3};
    use std::collections::{HashMap, HashSet};

    fn slab(top: f64) -> VoxelShape {
        VoxelShape::from_box(Aabb::new(Vec3::ZERO, Vec3::new(1.0, top, 1.0))).unwrap()
    }
    fn table(
        registry: &'static BlockRegistry,
        shapes: Vec<VoxelShape>,
    ) -> CachedCollisionRegistry<'static> {
        CachedCollisionRegistry {
            registry,
            state_shapes: vec![1],
            grid_count: shapes.len(),
            canonical_identities: true,
            contexts: HashMap::new(),
            outline_edges: HashMap::from([(1, shapes[1].edges())]),
            scaffolding_collision: HashSet::new(),
            block_entity_shapes: HashSet::new(),
            shapes,
        }
    }
    fn registry() -> &'static BlockRegistry {
        let facts = r#"{"states":[["test:slab",false,false,"Block{test:slab}",{"id":"test:slab"}]],"defaults":{"test:slab":0}}"#;
        Box::leak(Box::new(
            BlockRegistry::from_facts_json(facts.as_bytes()).unwrap(),
        ))
    }

    #[test]
    fn equal_tables_are_one_and_keep_each_shapes_identity() {
        let registry = registry();
        let shapes = || vec![VoxelShape::empty(), slab(0.5), slab(0.5)];
        let game = table(registry, shapes()).shared();
        let generator = table(registry, shapes()).shared();
        assert!(Arc::ptr_eq(&game, &generator));
        // Equal shapes of one table stay apart, as the files have them.
        assert!(!game.shapes[1].same_identity(&game.shapes[2]));
    }

    #[test]
    fn a_table_that_differs_stays_separate() {
        let registry = registry();
        // Not a multiple of 1/8, to which `from_box` would round the changed bit away.
        let top = 0.3_f64;
        let shapes = || vec![VoxelShape::empty(), slab(top)];
        let game = table(registry, shapes()).shared();
        let differs = |change: &dyn Fn(&mut CachedCollisionRegistry<'static>)| {
            let mut other = table(registry, shapes());
            change(&mut other);
            !Arc::ptr_eq(&game, &other.shared())
        };
        assert!(!differs(&|_| {}));
        assert!(differs(&|t| {
            t.shapes[1] = slab(f64::from_bits(top.to_bits() + 1));
        }));
        assert!(differs(&|t| {
            t.shapes[0] = VoxelShape::empty().fresh_identity();
        }));
        assert!(differs(&|t| t.state_shapes[0] = 0));
        assert!(differs(&|t| {
            t.contexts.insert(BlockStateId(0), [None; 9]);
        }));
        assert!(differs(&|t| {
            t.block_entity_shapes.insert(BlockStateId(0));
        }));
        assert!(differs(&|t| t.registry = self::registry()));
    }
}
