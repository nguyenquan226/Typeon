//! Benchmarks for `ime-engine` key processing latency (NFR-01: p99 < 1 ms).

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use ime_engine::{Engine, EngineConfig, InputMethodKind, KeyInput};

fn bench_telex_words(c: &mut Criterion) {
    let words = ["tieengs", "dduowcj", "thuowng", "sooocs", "nguyeenx"];
    c.bench_function("telex_process_word_batch", |b| {
        b.iter(|| {
            let mut engine = Engine::new(EngineConfig {
                input_method: InputMethodKind::Telex,
                ..EngineConfig::default()
            });
            for word in words {
                for ch in word.chars() {
                    black_box(engine.process(KeyInput::Char(ch)));
                }
                black_box(engine.commit());
            }
        });
    });
}

fn bench_vni_words(c: &mut Criterion) {
    let words = ["tie61ng", "d9u7o7c5", "thu7o7ng", "Viet65", "nguye64n"];
    c.bench_function("vni_process_word_batch", |b| {
        b.iter(|| {
            let mut engine = Engine::new(EngineConfig {
                input_method: InputMethodKind::Vni,
                ..EngineConfig::default()
            });
            for word in words {
                for ch in word.chars() {
                    black_box(engine.process(KeyInput::Char(ch)));
                }
                black_box(engine.commit());
            }
        });
    });
}

criterion_group!(benches, bench_telex_words, bench_vni_words);
criterion_main!(benches);
