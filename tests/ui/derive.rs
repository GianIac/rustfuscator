use rust_code_obfuscator::Obfuscate;

#[derive(Obfuscate)]
enum NotAStruct {
    Value,
}

#[derive(Obfuscate)]
struct Tuple(String);

#[derive(Obfuscate)]
struct Unsupported {
    values: Vec<u8>,
}

fn main() {}
