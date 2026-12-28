use rust_code_obfuscator::{obfuscate_num, obfuscate_str, obfuscate_string};

fn main() {
    let text = "runtime";
    let _ = obfuscate_str!(text);
    let _ = obfuscate_string!(text);
    let _ = obfuscate_num!(1 + 2);
}
