// Criterion-бенчи: кодеки (чанки и слои) + сегменты (query/recovery).
//
//   cargo bench --bench bench              # полный прогон со статистикой
//   cargo bench --bench bench -- --quick   # быстро, без статистики

use std::fs;
use std::path::Path;

use criterion::{Criterion, Throughput, black_box, criterion_group, criterion_main};
use minits::gorilla::{BitReader, BitWriter};
use minits::{Db, Label, Point, gorilla};

const BASE: i64 = 1_700_000_000_000;
const CHUNK_LEN: usize = 120;
const N_CHUNKS: usize = 1000;

fn labels(pairs: &[(&str, &str)]) -> Vec<Label> {
    pairs
        .iter()
        .map(|(k, v)| Label::new(k.to_string(), v.to_string()))
        .collect()
}

/// квантованные значения + ровный ts — профиль реальных метрик
fn pts(from: u64, n: u64) -> Vec<Point> {
    (0..n)
        .map(|i| {
            let i = from + i;
            let v = 40.0 + ((i as f64 * 0.05).sin() * 10.0).round() / 10.0;
            Point::new(BASE + i as i64 * 1000, v)
        })
        .collect()
}

// ---------------- кодеки ----------------

fn codec_benches(c: &mut Criterion) {
    let total = (CHUNK_LEN * N_CHUNKS) as u64;
    let chunks: Vec<Vec<Point>> = (0..N_CHUNKS as u64)
        .map(|c| pts(c * CHUNK_LEN as u64, CHUNK_LEN as u64))
        .collect();
    let flat: Vec<Point> = chunks.concat();

    // сжатие — не тайминг, а свойство данных; печатаем один раз
    let encoded: Vec<Vec<u8>> = chunks.iter().map(|c| gorilla::encode_chunk(c)).collect();
    let bytes: usize = encoded.iter().map(|e| e.len()).sum();
    println!("\n=== compression ({} points) ===", total);
    println!("  whole chunk: {:.2} bits/point (raw ts+value = 128)", bytes as f64 * 8.0 / total as f64);

    // потоки слоёв для decode-бенчей
    let ts_stream = {
        let mut w = BitWriter::new();
        let (mut p, mut d) = (BASE as u64, 0i64);
        for pt in &flat {
            d = gorilla::encode_timestamp(&mut w, pt.timestamp as u64, p, d);
            p = pt.timestamp as u64;
        }
        w.into_bytes()
    };
    let v_stream = {
        let first = flat[0].value.to_bits();
        let mut w = BitWriter::new();
        let (mut pb, mut pl, mut pt) = (first, 0u32, 0u32);
        for point in &flat {
            (pb, pl, pt) = gorilla::encode_value(&mut w, point.value, pb, pl, pt);
        }
        w.into_bytes()
    };
    println!("  timestamps:  {:.2} bits/point", ts_stream.len() as f64 * 8.0 / total as f64);
    println!("  values:      {:.2} bits/point", v_stream.len() as f64 * 8.0 / total as f64);

    let mut g = c.benchmark_group("codec");
    g.throughput(Throughput::Elements(total));

    g.bench_function("chunk_encode", |b| {
        b.iter(|| chunks.iter().map(|c| gorilla::encode_chunk(black_box(c))).collect::<Vec<_>>())
    });
    g.bench_function("chunk_decode", |b| {
        b.iter(|| encoded.iter().map(|e| gorilla::decode_chunk(black_box(e)).unwrap().len()).sum::<usize>())
    });

    g.bench_function("ts_encode", |b| {
        b.iter(|| {
            let mut w = BitWriter::new();
            let (mut p, mut d) = (BASE as u64, 0i64);
            for pt in black_box(&flat) {
                d = gorilla::encode_timestamp(&mut w, pt.timestamp as u64, p, d);
                p = pt.timestamp as u64;
            }
            w
        })
    });
    g.bench_function("ts_decode", |b| {
        b.iter(|| {
            let mut r = BitReader::new(black_box(&ts_stream));
            let (mut p, mut d) = (BASE as u64, 0i64);
            let mut n = 0usize;
            for _ in 0..total {
                let (ts, dd) = gorilla::decode_timestamp(&mut r, p, d).unwrap();
                p = ts;
                d = dd;
                n += 1;
            }
            n
        })
    });

    g.bench_function("value_encode", |b| {
        b.iter(|| {
            let first = flat[0].value.to_bits();
            let mut w = BitWriter::new();
            let (mut pb, mut pl, mut pt) = (first, 0u32, 0u32);
            for point in black_box(&flat) {
                (pb, pl, pt) = gorilla::encode_value(&mut w, point.value, pb, pl, pt);
            }
            w
        })
    });
    g.bench_function("value_decode", |b| {
        b.iter(|| {
            let first = flat[0].value.to_bits();
            let mut r = BitReader::new(black_box(&v_stream));
            let (mut pb, mut pl, mut pt) = (first, 0u32, 0u32);
            let mut n = 0usize;
            for _ in 0..total {
                let (_, b, l, t) = gorilla::decode_value(&mut r, pb, pl, pt).unwrap();
                (pb, pl, pt) = (b, l, t);
                n += 1;
            }
            n
        })
    });

    g.bench_function("bitio_write64", |b| {
        b.iter(|| {
            let mut w = BitWriter::new();
            for i in 0..total {
                w.put_bits(black_box(i as u64), 64);
            }
            w
        })
    });
    let bit_stream = {
        let mut w = BitWriter::new();
        for i in 0..total {
            w.put_bits(i as u64, 64);
        }
        w.into_bytes()
    };
    g.bench_function("bitio_read64", |b| {
        b.iter(|| {
            let mut r = BitReader::new(black_box(&bit_stream));
            let mut acc = 0u64;
            for _ in 0..total {
                acc ^= r.read_bits(64).unwrap();
            }
            acc
        })
    });

    g.finish();
    let _ = (&ts_stream, &v_stream);
}

// ---------------- сегменты ----------------

fn count_segments(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_str()
                .unwrap()
                .starts_with("seg-")
        })
        .count()
}

fn segment_benches(c: &mut Criterion) {
    let dir = Path::new("./bench-db");
    let _ = fs::remove_dir_all(dir);

    let cpu = labels(&[("__name__", "cpu.load"), ("host", "web1")]);
    let per_segment: u64 = 66_000;

    let mut g = c.benchmark_group("segments");

    let mut written: u64 = 0;
    for &target in &[1usize, 10, 50, 100] {
        // setup: дописываем до target сегментов
        let mut db = Db::open(dir).unwrap();
        while count_segments(dir) < target {
            db.write(cpu.clone(), pts(written, per_segment)).unwrap();
            written += per_segment;
        }
        drop(db);

        // integrity check один раз, вне тайминга
        {
            let db = Db::open(dir).unwrap();
            assert_eq!(
                db.query(cpu.clone(), 0, i64::MAX).unwrap().len() as u64,
                written,
                "data loss at {} segments",
                target
            );
        }

        g.bench_function(format!("reopen/{target}seg"), |b| {
            b.iter(|| Db::open(black_box(dir)).unwrap())
        });

        let db = Db::open(dir).unwrap();
        g.bench_function(format!("query_full/{target}seg"), |b| {
            b.iter(|| db.query(black_box(cpu.clone()), 0, i64::MAX).unwrap().len())
        });

        let mid = BASE + (written / 2) as i64 * 1000;
        g.bench_function(format!("query_window/{target}seg"), |b| {
            b.iter(|| {
                db.query(black_box(cpu.clone()), black_box(mid), black_box(mid + 60_000))
                    .unwrap()
                    .len()
            })
        });
        drop(db);
    }

    g.finish();
    let _ = fs::remove_dir_all(dir);
}

criterion_group!(benches, codec_benches, segment_benches);
criterion_main!(benches);
