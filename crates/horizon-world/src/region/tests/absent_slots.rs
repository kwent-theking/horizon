//! What tells a slot without a chunk, or without an `.mcc`, before the region file is asked.
use super::*;

/// The folder is listed once instead of a removal tried for every inline
/// chunk, and that leaves the folder as removing each would: files no stub
/// names go, before and after the listing, other regions' files stay, and
/// an `.mcc` this handle writes after it goes when its chunk is inline again.
#[test]
fn unused_externals_go_without_a_removal_for_every_chunk() {
    let dir = scratch_folder();
    let path = dir.join("r.-1.0.mca");
    let region_position = ChunkPos::new(-1, 0);
    let record = |fill: u8, len: usize| ChunkRecord {
        compression: Compression::None,
        compressed: vec![fill; len],
        timestamp: u32::from(fill),
    };
    let externals = || {
        let mut names: Vec<_> = fs::read_dir(&*dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".mcc"))
            .collect();
        names.sort();
        names
    };
    // Left by a crash: before the listing, right after it, and the last slot.
    let leftovers = [3, REMOVALS_BEFORE_LISTING as usize, 1023];
    for i in leftovers {
        fs::write(external_path(&dir, position(region_position, i)), b"old").unwrap();
    }
    for name in ["c.5.0.mcc", "c.x.0.mcc"] {
        fs::write(dir.join(name), b"not this region's").unwrap();
    }
    let mut region = RegionFile::open_writable(&path, true).unwrap();
    for batch in 0..16 {
        for i in batch * 64..(batch + 1) * 64 {
            region
                .write(position(region_position, i), &record(1, 10))
                .unwrap();
        }
        region.sync().unwrap();
    }
    assert_eq!(externals(), ["c.5.0.mcc", "c.x.0.mcc"]);
    // The first ones, the listing, and the two leftovers it found.
    assert_eq!(region.removals_tried, REMOVALS_BEFORE_LISTING + 3);

    let chunk = position(region_position, 500);
    region.write(chunk, &record(2, 256 * SECTOR)).unwrap();
    region.sync().unwrap();
    assert!(external_path(&dir, chunk).exists());
    region.write(chunk, &record(3, 10)).unwrap();
    region.sync().unwrap();
    assert!(!external_path(&dir, chunk).exists());
    // Written oversized and inline in one batch, then oversized and cleared.
    region.write(chunk, &record(4, 256 * SECTOR)).unwrap();
    region.write(chunk, &record(5, 10)).unwrap();
    region.sync().unwrap();
    assert!(!external_path(&dir, chunk).exists());
    region.write(chunk, &record(6, 256 * SECTOR)).unwrap();
    region.sync().unwrap();
    region.clear(chunk, 7).unwrap();
    region.sync().unwrap();
    assert_eq!(externals(), ["c.5.0.mcc", "c.x.0.mcc"]);
    drop(region);
}

/// The slots a folder listing clears: any file name `remove_file` could match
/// counts as there, whatever its case or kind.
#[test]
fn a_folder_listing_clears_only_slots_without_an_mcc() {
    let dir = scratch_folder();
    fs::write(dir.join("c.0.0.mcc"), b"").unwrap();
    fs::write(dir.join("C.31.1.MCC"), b"").unwrap();
    fs::create_dir(dir.join("c.31.31.mcc")).unwrap();
    for other in ["c.32.0.mcc", "c.-1.0.mcc", ".c.2.0.mcc.tmp", "r.0.0.mca"] {
        fs::write(dir.join(other), b"").unwrap();
    }
    let absent = slots_without_external(&dir, ChunkPos::new(0, 0)).unwrap();
    let there: Vec<usize> = (0..1024)
        .filter(|i| absent[i / 64] & (1u64 << (i % 64)) == 0)
        .collect();
    assert_eq!(there, [0, 63, 1023]);
    assert!(slots_without_external(&dir.join("gone"), ChunkPos::new(0, 0)).is_err());
}

/// [`HeldChunks`] follows the header in memory: through writes, clears, a
/// batch dropped by a failed sync, and a reopened file.
#[test]
fn held_chunks_follow_the_header_in_memory() {
    let folder = scratch_folder();
    let (mut region, drive) = sim_region(&folder);
    let held = region.held_chunks();
    let check = |region: &RegionFile, want: &[usize]| {
        let found: Vec<usize> = (0..1024)
            .filter(|&i| held.holds(position(region.position, i)))
            .collect();
        assert_eq!(found, want);
        let placed: Vec<usize> = (0..1024).filter(|&i| region.offsets[i] != 0).collect();
        assert_eq!(found, placed);
    };
    check(&region, &[]);
    for i in [0, 63, 64, 1023] {
        region
            .write(
                position(region.position, i),
                &slot_0(Compression::None, 1, i == 64),
            )
            .unwrap();
    }
    check(&region, &[0, 63, 64, 1023]);
    region.sync().unwrap();
    region.clear(position(region.position, 63), 2).unwrap();
    region
        .write(
            position(region.position, 5),
            &slot_0(Compression::None, 2, false),
        )
        .unwrap();
    check(&region, &[0, 5, 64, 1023]);
    // The sectors can't be synced: the batch is dropped.
    let next = drive.borrow().ops;
    drive.borrow_mut().fail = Some(next);
    assert!(region.sync().is_err());
    check(&region, &[0, 63, 64, 1023]);

    let disk = Disk::Sim(sim::Handle::new(drive.clone()));
    let reopened = RegionFile::from_file(folder.join("r.0.0.mca"), disk, false).unwrap();
    let held = reopened.held_chunks();
    for i in 0..1024 {
        assert_eq!(
            held.holds(position(region.position, i)),
            [0, 63, 64, 1023].contains(&i),
            "slot {i}"
        );
    }
}
