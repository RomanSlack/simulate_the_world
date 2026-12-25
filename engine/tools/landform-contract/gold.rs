#[path = "../../layers/procgen-core/src/seed.rs"] #[allow(dead_code)] mod seed;
fn main() { println!("{:?}", seed::pcg4d([1, 2, 3, 4])); }
