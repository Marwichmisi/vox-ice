//! Criterion benchmarks for vox-core hot paths (E2 evidence).
//! Run: cargo bench -p vox-core --bench core_bench

use criterion::Criterion;
use std::hint::black_box;
use vox_core::{Command, Document, Journal, Model, VoxelEdit};

fn bench_model(c: &mut Criterion) {
    let mut m = Model::new([64, 64, 64]).unwrap();
    c.bench_function("model_set_get", |b| {
        b.iter(|| {
            m.set(black_box(17), black_box(31), black_box(47), black_box(9))
                .unwrap();
            black_box(m.get(17, 31, 47).unwrap())
        })
    });
    c.bench_function("model_voxel_count_64cubed_sparse", |b| {
        b.iter(|| black_box(m.voxel_count()))
    });
}

fn bench_commands(c: &mut Criterion) {
    let mut doc = Document::default();
    doc.models.push(Model::new([32, 32, 32]).unwrap());
    let mut journal = Journal::default();
    c.bench_function("apply_set_voxels_100", |b| {
        let edits: Vec<VoxelEdit> = (0..100u8)
            .map(|i| VoxelEdit {
                x: i % 32,
                y: (i * 7) % 32,
                z: (i * 13) % 32,
                index: 3,
            })
            .collect();
        b.iter(|| {
            let cmd = Command::SetVoxels {
                model: 0,
                voxels: edits.clone(),
            };
            black_box(vox_core::apply(&mut doc, &mut journal, &cmd).unwrap());
            journal.undo(&mut doc);
        })
    });
}

fn bench_flood(c: &mut Criterion) {
    let mut m = Model::new([64, 64, 64]).unwrap();
    for z in 0..64u32 {
        for y in 0..64u32 {
            for x in 0..64u32 {
                if (x + y + z) % 3 == 0 {
                    m.set(x, y, z, 5).unwrap();
                }
            }
        }
    }
    c.bench_function("flood_region_64cubed", |b| {
        b.iter(|| black_box(vox_core::ops::flood_region(&m, [0, 0, 0], true).len()))
    });
}

fn bench_transforms(c: &mut Criterion) {
    let mut m = Model::new([48, 48, 48]).unwrap();
    for z in 0..48u32 {
        for y in 0..48u32 {
            for x in 0..48u32 {
                if (x * 31 + y * 17 + z * 13) % 7 == 0 {
                    m.set(x, y, z, 4).unwrap();
                }
            }
        }
    }
    c.bench_function("rotate90_48cubed", |b| {
        b.iter(|| black_box(vox_core::transform::rot90(&m, 2, 1).unwrap().voxel_count()))
    });
    c.bench_function("dilate_48cubed", |b| {
        b.iter(|| black_box(vox_core::transform::dilate(&m).unwrap().voxel_count()))
    });
}

criterion::criterion_group!(
    benches,
    bench_model,
    bench_commands,
    bench_flood,
    bench_transforms
);
criterion::criterion_main!(benches);
