use super::*;

// The skip-pass tests short-circuit before conversion. Exercise the adapters
// themselves, without putting them on transform's enlarged compiler stack.
#[test]
#[cfg_attr(debug_assertions, ignore = "deep-chain coverage runs in release")]
fn chain_round_trip() {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let round_trip = |source| {
                let arena = Allocator::new();
                let mut ctx = parse(&arena, source);
                // SAFETY: both directions use handles from this context only.
                let mut bridge = convert::Context::new(unsafe { ctx.ast_mut() });
                let file = bridge.file().unwrap();
                bridge.replace(&file).unwrap();
                // Destruction of the compiler AST and printing are recursive and
                // are not what this small-stack test measures.
                stacker::maybe_grow(64 << 20, 64 << 20, || {
                    drop(file);
                    generate(&ctx, Default::default()).code
                })
            };

            let calls = include_str!("../../tests/fixture/skip-pass/long_call_chain.js");
            assert_eq!(round_trip(calls), calls);

            let optional =
                include_str!("../../tests/fixture/skip-pass/long_optional_call_chain.js");
            assert_eq!(round_trip(optional), optional);
        })
        .unwrap()
        .join()
        .unwrap();
}
