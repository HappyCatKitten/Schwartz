fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let input = args
        .get(1)
        .map(|p| std::fs::read(p).unwrap())
        .unwrap_or_default();
    let bytes = checkpoint_cross::bytes(&input);
    std::fs::write(&args[0], bytes).unwrap();
}
