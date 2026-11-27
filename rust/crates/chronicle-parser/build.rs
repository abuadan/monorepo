use std::{env, fs, path::PathBuf};

fn keyword_identifier(word: &str) -> String {
    word.split(['_', '-'])
        .map(|part| {
            let lowercase = part.to_ascii_lowercase();
            let mut chars = lowercase.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/keywords.txt");

    let data = fs::read_to_string("data/keywords.txt")?;
    let words = data
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>();

    if words.iter().any(|word| {
        !word.bytes().all(|byte| {
            byte.is_ascii_uppercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        }) || !word.as_bytes()[0].is_ascii_uppercase()
    }) {
        return Err(
            "keyword data contains a spelling that cannot be emitted as a Rust keyword entry"
                .into(),
        );
    }
    if words.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err("keyword data must be sorted and contain no duplicates".into());
    }

    let entries = words
        .iter()
        .map(|word| format!("(\"{word}\", {}),", keyword_identifier(word)))
        .collect::<Vec<_>>()
        .join("\n            ");
    let generated = format!(
        r#"macro_rules! for_all_keywords {{
    ($callback:ident) => {{
        $callback!([
            {entries}
        ]);
    }};
}}
"#
    );

    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    fs::write(output.join("keywords.rs"), generated)?;
    Ok(())
}
